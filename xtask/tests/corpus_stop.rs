//! Permanent end-to-end tests for WP-524: stopping `cargo xtask corpus target run`
//! forwards `SIGTERM`/`SIGINT` to the child process group (with bounded wait and
//! `SIGKILL` escalation), returns every jobserver token to the private FIFO,
//! leaves zero orphans, frees `<store>/lock`, and preserves atomic round
//! checkpoints.
//!
//! Every test creates its own private jobserver FIFO (never the host's) and
//! synchronises deterministically via an atomically-renamed ready file (no
//! sleeps for ordering).

#![cfg(target_os = "linux")]
#![allow(clippy::too_many_lines, reason = "end-to-end signal and store fixture setup")]

mod common;

use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use common::Fixture;
use slip_exec::jobserver::{self, Pool};
use slip_exec::process::{Child, Io, Limits};
use slip_exec::signals;
use slip_exec::store::{Access, Object, Store};
use slip_model::declared::Declared;
use slip_model::hash::content_digest;
use slip_model::json::{self, Value};
use slip_model::overlay::{Content, Overlay, OverlayFile};
use slip_model::{
    Command as Cmd, Configuration, Digest, End, FileRef, Job, Language, Observer, Origin, Phase,
    Plan, Run, RunRecord,
};
use xtask::corpus::{Layout, STOP_GRACE_MS_ENV};

const POOL_TOKENS: usize = 4;
const DEADLINE: Duration = Duration::from_secs(30);
const STANDIN_MODE_ENV: &str = "SLIP_WP524_MODE";
const STANDIN_READY_ENV: &str = "SLIP_WP524_READY";
const STANDIN_ARGV_ENV: &str = "SLIP_WP524_ARGV";
const STANDIN_STAGE_ENV: &str = "SLIP_WP524_STAGE";

fn xtask_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_xtask"))
}

fn kill_bin() -> &'static str {
    ["/bin/kill", "/usr/bin/kill"].into_iter().find(|p| Path::new(p).is_file()).unwrap_or("kill")
}

/// Private jobserver FIFO with `tokens` bytes pre-filled; keeps a read+write
/// handle open so neither side sees EOF/EPIPE.
fn private_fifo(dir: &Path, tokens: usize) -> (PathBuf, File) {
    let path = dir.join("jobserver.fifo");
    let status = Command::new("mkfifo").arg(&path).status().expect("mkfifo");
    assert!(status.success(), "mkfifo failed: {status}");
    let mut rw = OpenOptions::new().read(true).write(true).open(&path).unwrap();
    rw.write_all(&vec![b'+'; tokens]).unwrap();
    assert_eq!(jobserver::status(&path).unwrap(), tokens);
    (path, rw)
}

fn write_exec(path: &Path, body: &str) {
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// Stand-in clang++ driver that passes `corpus::judge` version + identity checks
/// and accepts every `-fsyntax-only` compile.
fn write_standin_clang(bin_dir: &Path) -> PathBuf {
    fs::create_dir_all(bin_dir).unwrap();
    let path = bin_dir.join("clang++-19");
    let root = bin_dir.parent().expect("fixture root");
    let hold_dir = root.join("clang-hold");
    let starts_dir = root.join("clang-starts");
    let body = format!(
        "#!/bin/sh\nPATH=\"${{PATH:-/usr/bin:/bin}}\"\nverbose=; libcxx=; nobuiltin=; probe=\nfor a in \"$@\"; do\n  case \"$a\" in\n    \
         -v) verbose=1 ;;\n    -stdlib=libc++) libcxx=1 ;;\n    -nobuiltininc) nobuiltin=1 ;;\n    \
         */empty.cpp) probe=1 ;;\n  esac\ndone\nif [ -n \"$verbose\" ]; then\n  \
         echo 'clang version 19.1.7 (stand-in)' >&2\n  \
         printf 'InstalledDir: %s\\n' \"$(dirname \"$(readlink -f \"$0\")\")\" >&2\nfi\n\
         if [ -n \"$probe\" ]; then\n{}  exit 0\nfi\n\
         starts_dir='{}'\n\
         if [ -d \"$starts_dir\" ]; then\n\
           printf '%s\\n' \"$$\" > \"$starts_dir/start.$$\"\n\
         fi\n\
         hold_dir='{}'\n\
         if [ -d \"$hold_dir\" ]; then\n\
           slow=0\n\
           if [ -d \"$starts_dir\" ] && mkdir \"$hold_dir/trapper\" 2>/dev/null; then\n\
             slow=1\n\
             trap 'sleep 0.25; exit 0' TERM\n\
           fi\n\
           sleep 60 &\n\
           g=$!\n\
           tmp=\"$hold_dir/pid.$$.tmp\"\n\
           printf '%s\\n%s\\n' \"$$\" \"$g\" > \"$tmp\"\n\
           mv \"$tmp\" \"$hold_dir/pid.$$\"\n\
           wait\n\
           if [ \"$slow\" = 1 ]; then exit 0; fi\n\
         fi\n\
         exit 0\n",
        common::standin_probe_sh(),
        starts_dir.display(),
        hold_dir.display()
    );
    write_exec(&path, &body);
    // Also provide `clang++` and `clang-19` symlinks in case the corpus config asks for either.
    for alias in ["clang++", "clang-19", "clang"] {
        let p = bin_dir.join(alias);
        if !p.exists() {
            let _ = std::os::unix::fs::symlink(&path, &p);
        }
    }
    path
}

fn write_toolchain_json(stage: &Path, clangxx: &Path) {
    let doc = Value::Object(vec![
        ("target".to_owned(), Value::Str("aarch64-unknown-linux-gnu".to_owned())),
        ("kiln_pin".to_owned(), Value::Str("107764d22".to_owned())),
        ("clang_compat".to_owned(), Value::Int(19)),
        ("llvm_dir".to_owned(), Value::Str("/usr/lib/llvm-19".to_owned())),
        ("llvm_major".to_owned(), Value::Int(19)),
        ("clangxx".to_owned(), Value::Str(clangxx.display().to_string())),
        ("libcxx_include_base".to_owned(), Value::Null),
        ("libcxx_include_dirs".to_owned(), Value::Array(Vec::new())),
        ("gcc".to_owned(), Value::Null),
        ("libstdcxx_include_dirs".to_owned(), Value::Array(Vec::new())),
        ("resource_dir".to_owned(), Value::Str("/usr/lib/llvm-19/lib/clang/19".to_owned())),
        ("search".to_owned(), json::parse(common::standin_search_json().as_bytes()).unwrap()),
    ]);
    fs::write(stage.join("toolchain.json"), json::write_pretty(&doc).unwrap()).unwrap();
}

/// Wrapper executable that forwards argv through an env var into this test
/// binary's `wp524_standin_slip_entry` test function.
fn write_standin_slip_wrapper(dir: &Path) -> PathBuf {
    let wrapper = dir.join("standin-slip");
    let exe = std::env::current_exe().unwrap();
    let body = format!(
        "#!/bin/sh\n\
         if [ \"$1\" = toolchain ]; then\n\
           cat \"${{{STANDIN_STAGE_ENV}}}/toolchain.json\"\n\
           exit 0\n\
         fi\n\
         args=''\n\
         for a in \"$@\"; do\n\
           args=\"$args$a\n\"\n\
         done\n\
         export {STANDIN_ARGV_ENV}=\"$args\"\n\
         exec '{}' --exact wp524_standin_slip_entry --nocapture --test-threads=1 -q\n",
        exe.display()
    );
    write_exec(&wrapper, &body);
    wrapper
}

/// Stubborn wrapper that ignores `SIGTERM`, spawns a grandchild `sleep 60` in
/// its own process group, writes `<leader_pid> <grandchild_pid>` atomically to
/// the ready file, and waits indefinitely (until `SIGKILL`).
fn write_stubborn_slip(dir: &Path) -> PathBuf {
    let wrapper = dir.join("stubborn-slip");
    let body = format!(
        "#!/bin/sh\n\
         trap '' TERM\n\
         sleep 60 &\n\
         g=$!\n\
         tmp=\"${{{STANDIN_READY_ENV}}}.tmp\"\n\
         printf '%s\\n%s\\n' \"$$\" \"$g\" > \"$tmp\"\n\
         mv \"$tmp\" \"${{{STANDIN_READY_ENV}}}\"\n\
         wait\n"
    );
    write_exec(&wrapper, &body);
    wrapper
}

struct CorpusStopFixture {
    fx: Fixture,
    corpora: PathBuf,
    history: PathBuf,
    stage: PathBuf,
    bin_dir: PathBuf,
    fifo: PathBuf,
    _fifo_rw: File,
    standin_slip: PathBuf,
    ready_file: PathBuf,
}

impl CorpusStopFixture {
    fn new(name: &str) -> Self {
        Self::new_with_units(name, 2)
    }

    fn new_with_units(name: &str, unit_count: usize) -> Self {
        let fx = Fixture::new(name);
        let root = fx.root.clone();
        let corpora = root.join("corpora");
        let history = root.join("history");
        let stage = root.join("stage");
        let bin_dir = root.join("bin");
        fs::create_dir_all(&history).unwrap();
        fs::create_dir_all(&stage).unwrap();

        let layout = Layout::new(&corpora, "llvm");
        let ir_inc = layout.src.join("llvm/include/llvm/IR");
        let ir_lib = layout.src.join("llvm/lib/IR");
        fs::create_dir_all(&ir_inc).unwrap();
        fs::create_dir_all(&ir_lib).unwrap();
        fs::create_dir_all(&layout.build).unwrap();

        let clangxx = write_standin_clang(&bin_dir);
        write_toolchain_json(&stage, &clangxx);

        let pre_src = "namespace llvm { int sample_fn() { return 1; } }\n";
        let post_src = "namespace mason { int sample_fn() { return 1; } }\n";
        let build_real = fs::canonicalize(&layout.build).unwrap();
        let mk_entry = |p: &Path| {
            Value::Object(vec![
                ("directory".to_owned(), Value::Str(build_real.display().to_string())),
                ("file".to_owned(), Value::Str(p.display().to_string())),
                (
                    "arguments".to_owned(),
                    Value::Array(vec![
                        Value::Str("clang++-19".to_owned()),
                        Value::Str("-std=c++20".to_owned()),
                        Value::Str("-c".to_owned()),
                        Value::Str(p.display().to_string()),
                    ]),
                ),
            ])
        };
        let mut cdb_entries = Vec::with_capacity(unit_count);
        let mut tu_lines = String::new();
        for i in 0..unit_count {
            let name =
                if i == 0 { "sample.cpp".to_owned() } else { format!("sample{}.cpp", i + 1) };
            let tu = ir_lib.join(name);
            fs::write(&tu, pre_src).unwrap();
            let tu_real = fs::canonicalize(&tu).unwrap();
            cdb_entries.push(mk_entry(&tu_real));
            tu_lines.push_str(&tu_real.display().to_string());
            tu_lines.push('\n');
        }
        let cdb = Value::Array(cdb_entries);
        fs::write(layout.database(), json::write_pretty(&cdb).unwrap()).unwrap();
        fs::write(stage.join("tu_paths.txt"), tu_lines).unwrap();
        fs::write(stage.join("build_path.txt"), build_real.display().to_string()).unwrap();
        fs::write(stage.join("pre.cpp"), pre_src).unwrap();
        fs::write(stage.join("post.cpp"), post_src).unwrap();

        let (fifo, fifo_rw) = private_fifo(&root, POOL_TOKENS);
        let standin_slip = write_standin_slip_wrapper(&root);
        let ready_file = root.join("ready.txt");
        Self {
            fx,
            corpora,
            history,
            stage,
            bin_dir,
            fifo,
            _fifo_rw: fifo_rw,
            standin_slip,
            ready_file,
        }
    }

    fn path_env(&self) -> String {
        let base = std::env::var("PATH").unwrap_or_default();
        format!("{}:{base}", self.bin_dir.display())
    }

    fn xtask_cmd(&self, slip: &Path, mode: &str) -> Command {
        let mut cmd = Command::new(xtask_bin());
        cmd.args([
            "corpus",
            "target",
            "run",
            "lib-ir-slice",
            "--history-dir",
            &self.history.display().to_string(),
            "--keep",
            "--slip",
            &slip.display().to_string(),
            "-j",
            "3",
        ])
        .env("SLIP_CORPUS_DIR", &self.corpora)
        .env("MAKEFLAGS", format!("-j --jobserver-auth=fifo:{}", self.fifo.display()))
        .env("PATH", self.path_env())
        .env(STANDIN_MODE_ENV, mode)
        .env(STANDIN_READY_ENV, &self.ready_file)
        .env(STANDIN_STAGE_ENV, &self.stage)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        cmd
    }
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).map(String::as_str)
}

fn write_atomic(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes).unwrap();
    fs::rename(&tmp, path).unwrap();
}

fn build_fixture_plan(stage: &Path) -> (Plan, Digest, Vec<(Digest, Vec<u8>)>) {
    let tu_paths: Vec<String> = fs::read_to_string(stage.join("tu_paths.txt"))
        .unwrap()
        .lines()
        .map(ToOwned::to_owned)
        .collect();
    let build_path = fs::read_to_string(stage.join("build_path.txt")).unwrap();
    let pre = fs::read(stage.join("pre.cpp")).unwrap();
    let mut observers = Vec::new();
    let mut obs_info = Vec::new();
    for (idx, tu_path) in tu_paths.into_iter().enumerate() {
        let main_ref = FileRef {
            path: tu_path.as_bytes().to_vec(),
            size: pre.len() as u64,
            content: content_digest(&pre),
        };
        let cmd = Cmd {
            directory: build_path.clone().into_bytes(),
            argv: vec![
                b"clang++-19".to_vec(),
                b"-std=c++20".to_vec(),
                b"-c".to_vec(),
                tu_path.as_bytes().to_vec(),
            ],
            env: Vec::new(),
        };
        let obs_id = cmd.observer_id();
        observers.push(Observer {
            id: obs_id,
            language: Language::Cxx,
            main: main_ref,
            command: cmd,
            cost_hint: 100,
            origins: vec![Origin { configuration: 0, entry: idx as u64 }],
        });
        obs_info.push((obs_id, tu_path.into_bytes()));
    }
    observers.sort_by(|a, b| b.cost_hint.cmp(&a.cost_hint).then_with(|| a.id.cmp(&b.id)));
    let db_path = Path::new(&build_path).join("compile_commands.json");
    let db_bytes = fs::read(&db_path).unwrap();
    let plan = Plan {
        tool_slip: "0.0.0".to_owned(),
        tool_kiln: "1.4.0".to_owned(),
        closed_world: true,
        configurations: vec![Configuration {
            name: "default".to_owned(),
            database: FileRef {
                path: db_path.into_os_string().into_encoded_bytes(),
                content: content_digest(&db_bytes),
                size: db_bytes.len() as u64,
            },
        }],
        observers,
        excluded: Vec::new(),
    };
    let bytes = plan.to_bytes();
    let plan_id = slip_model::formats::content_id(&bytes).unwrap();
    (plan, plan_id, obs_info)
}

fn now_unix_ns() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX))
}

fn publish_dummy_run(
    store: &Store,
    plan_id: Digest,
    obs_ids: &[Digest],
    phase: Phase,
    round: u64,
) -> PathBuf {
    let jobs: Vec<Job> = obs_ids
        .iter()
        .map(|&observer| Job {
            observer,
            attempt: 1,
            end: End::Completed,
            shard: None,
            queued_ns: 0,
            wall_ns: 1_000_000,
            cpu_ns: 1_000_000,
            peak_rss: 4096,
            estimate: 0,
            verify: None,
        })
        .collect();
    let run = RunRecord {
        run: Run {
            tool_slip: "slip 0.0.0".to_owned(),
            tool_kiln: "kiln 0.0.0".to_owned(),
            plan: plan_id,
            phase,
            round,
            started_unix_ns: now_unix_ns(),
            wall_ns: 1_000_000,
            cores: 1,
            workers_max: 1,
            memory_budget: 0,
            peak_rss_sum: 4096,
        },
        jobs,
    };
    store.publish_run(&plan_id, phase, round, run.run.started_unix_ns, &run.to_bytes()).unwrap()
}

/// Stand-in `slip` entry point invoked only when `SLIP_WP524_ARGV` is set.
#[test]
fn wp524_standin_slip_entry() {
    let Some(raw_args) = std::env::var_os(STANDIN_ARGV_ENV) else { return };
    let args: Vec<String> = raw_args.to_string_lossy().lines().map(ToOwned::to_owned).collect();
    let mode = std::env::var(STANDIN_MODE_ENV).unwrap_or_default();
    let ready = PathBuf::from(std::env::var(STANDIN_READY_ENV).unwrap());
    let stage = PathBuf::from(std::env::var(STANDIN_STAGE_ENV).unwrap());

    if args.first().map(String::as_str) == Some("toolchain") {
        let text = fs::read_to_string(stage.join("toolchain.json")).unwrap();
        print!("{text}");
        let _ = std::io::stdout().flush();
        return;
    }

    let (plan, plan_id, obs_info) = build_fixture_plan(&stage);
    let obs_ids: Vec<Digest> = obs_info.iter().map(|(id, _)| *id).collect();
    let store_dir = PathBuf::from(flag_value(&args, "--store").expect("missing --store"));

    // Hold-mid-plan mode (in `migrate run`) or hold-mid-judge mode (in `parse`).
    let should_hold = (mode == "hold-mid-plan"
        && args.first().map(String::as_str) == Some("migrate")
        && args.get(1).map(String::as_str) == Some("run"))
        || (mode == "hold-mid-judge" && args.first().map(String::as_str) == Some("parse"));

    if should_hold {
        let store = Store::open(&store_dir, Access::Exclusive).unwrap();
        assert!(signals::install(Box::new(slip_exec::pool::cleanup_on_signal(&store))));
        let pool = Pool::from_env().with_jobs(3);
        // Hold 1 implicit + 2 real FIFO tokens so stopping MUST return 2 bytes.
        let _tokens: Vec<_> = (0..3).map(|_| pool.acquire()).collect();
        let mut sleep_cmd = Command::new("sleep");
        sleep_cmd.arg("60");
        let worker = Child::spawn(&sleep_cmd, Io::null(), &Limits::default()).unwrap();
        let worker_pid = worker.id();
        let rounds_dir = flag_value(&args, "--rounds-dir").map(PathBuf::from);
        if let Some(dir) = &rounds_dir {
            let cp = Value::Object(vec![
                ("round".to_owned(), Value::Int(1)),
                ("stop_reason".to_owned(), Value::Str("in_progress".to_owned())),
            ]);
            write_atomic(&dir.join("round-1.json"), json::write_pretty(&cp).unwrap().as_bytes());
        }
        // test-scratch: not a path: records stand-in slip PID for orphan check after signal
        let slip_pid = std::process::id();
        let info = format!(
            "{}\n{}\n{}\n{}\n",
            slip_pid,
            worker_pid,
            store_dir.display(),
            rounds_dir.as_ref().map_or_else(String::new, |p| p.display().to_string())
        );
        write_atomic(&ready, info.as_bytes());
        // Block until the forwarded signal terminates this process cleanly.
        while signals::interrupted().is_none() {
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = signals::finish(std::process::ExitCode::SUCCESS);
        unreachable!("signals::finish terminates interrupted stand-in");
    }

    match (args.first().map(String::as_str), args.get(1).map(String::as_str)) {
        (Some("plan"), _) => {
            let store = Store::open(&store_dir, Access::Exclusive).unwrap();
            let id = store.publish_plan(&plan.to_bytes()).unwrap();
            println!("plan {id}");
            let _ = std::io::stdout().flush();
            drop(store);
        }
        (Some("migrate"), Some("run")) => {
            let store = Store::open(&store_dir, Access::Exclusive).unwrap();
            let pool = Pool::from_env().with_jobs(3);
            let tokens: Vec<_> = (0..3).map(|_| pool.acquire()).collect();
            let pid_plan = store.publish_plan(&plan.to_bytes()).unwrap();
            assert_eq!(pid_plan, plan_id);

            let pre = fs::read(stage.join("pre.cpp")).unwrap();
            let post = fs::read(stage.join("post.cpp")).unwrap();
            let post_blob = store.publish_blob(&post).unwrap();
            let mut ov_files = Vec::new();
            let mut vfs_entries = Vec::new();
            let mut changed_files = Vec::new();
            let mut units_json = Vec::new();
            let mut dir_str = String::new();
            for (obs_id, tu_path) in &obs_info {
                ov_files.push(OverlayFile {
                    path: tu_path.clone(),
                    pre: Content { content: content_digest(&pre), size: pre.len() as u64 },
                    post: Content { content: post_blob, size: post.len() as u64 },
                    spans: Vec::new(),
                });
                let tu_str = String::from_utf8(tu_path.clone()).unwrap();
                let (d, base_str) = tu_str.rsplit_once('/').unwrap();
                dir_str = d.to_owned();
                vfs_entries.push(Value::Object(vec![
                    ("name".to_owned(), Value::Str(base_str.to_owned())),
                    ("type".to_owned(), Value::Str("file".to_owned())),
                    (
                        "external-contents".to_owned(),
                        Value::Str(store.blob_path(&post_blob).display().to_string()),
                    ),
                ]));
                changed_files.push(Value::Str(tu_str.clone()));
                units_json.push(Value::Object(vec![
                    ("observer".to_owned(), Value::Str(obs_id.to_string())),
                    ("main_path".to_owned(), Value::Str(tu_str)),
                    ("round0_status".to_owned(), Value::Str("ok".to_owned())),
                    ("edited".to_owned(), Value::Bool(true)),
                    ("frozen".to_owned(), Value::Bool(false)),
                    ("final_map_failed".to_owned(), Value::Bool(false)),
                    ("round_evidence".to_owned(), Value::Array(Vec::new())),
                    ("survey_digest_indeterminate".to_owned(), Value::Object(Vec::new())),
                    ("refusal_reasons".to_owned(), Value::Array(Vec::new())),
                    ("final_refusal_reasons".to_owned(), Value::Array(Vec::new())),
                ]));
            }
            let ov = Overlay {
                edits: content_digest(b"wp524-edits"),
                files: ov_files,
                spellings: Vec::new(),
                heads: Vec::new(),
                spelling_roles: Vec::new(),
                residue: Vec::new(),
            };
            let ov_id = store.publish_object(Object::Overlay, &ov.to_bytes()).unwrap();
            let decl = Declared::none();
            let decl_path = PathBuf::from(flag_value(&args, "--declared").unwrap());
            write_atomic(&decl_path, &decl.to_bytes());
            let patch_path = PathBuf::from(flag_value(&args, "--patch").unwrap());
            write_atomic(&patch_path, b"");
            let vfs_path = PathBuf::from(flag_value(&args, "--vfs").unwrap());
            let vfs_doc = Value::Object(vec![
                ("version".to_owned(), Value::Int(0)),
                ("case-sensitive".to_owned(), Value::Str("true".to_owned())),
                ("use-external-names".to_owned(), Value::Bool(false)),
                (
                    "roots".to_owned(),
                    Value::Array(vec![Value::Object(vec![
                        ("name".to_owned(), Value::Str(dir_str)),
                        ("type".to_owned(), Value::Str("directory".to_owned())),
                        ("contents".to_owned(), Value::Array(vfs_entries)),
                    ])]),
                ),
            ]);
            write_atomic(&vfs_path, json::write_pretty(&vfs_doc).unwrap().as_bytes());
            if let Some(rounds) = flag_value(&args, "--rounds-dir") {
                let cp = Value::Object(vec![
                    ("round".to_owned(), Value::Int(1)),
                    ("stop_reason".to_owned(), Value::Str("converged".to_owned())),
                ]);
                write_atomic(
                    &Path::new(rounds).join("round-1.json"),
                    json::write_pretty(&cp).unwrap().as_bytes(),
                );
            }
            let summary_path = PathBuf::from(flag_value(&args, "--summary").unwrap());
            let summary = Value::Object(vec![
                ("plan".to_owned(), Value::Str(plan_id.to_string())),
                ("tool_slip".to_owned(), Value::Str("0.0.0".to_owned())),
                ("tool_kiln".to_owned(), Value::Str("1.4.0".to_owned())),
                ("from".to_owned(), Value::Str("llvm".to_owned())),
                ("to".to_owned(), Value::Str("mason".to_owned())),
                ("max_rounds".to_owned(), Value::Int(8)),
                ("rounds_run".to_owned(), Value::Int(1)),
                ("stop_reason".to_owned(), Value::Str("refusal_free".to_owned())),
                ("plan_state".to_owned(), Value::Str("complete".to_owned())),
                ("ft1_unbound_pattern_fallback".to_owned(), Value::Int(0)),
                ("pins_added".to_owned(), Value::Int(0)),
                ("pin_budget".to_owned(), Value::Int(0)),
                ("pins_over_budget".to_owned(), Value::Bool(false)),
                ("macro_held".to_owned(), Value::Int(0)),
                ("macro_pin_none".to_owned(), Value::Int(0)),
                ("macro_pin_none_by_reason".to_owned(), Value::Object(Vec::new())),
                ("macro_edited_t1".to_owned(), Value::Int(0)),
                ("macro_edited_t2".to_owned(), Value::Int(0)),
                (
                    "stayer_census".to_owned(),
                    Value::Object(vec![
                        ("movers".to_owned(), Value::Int(1)),
                        ("stayers".to_owned(), Value::Int(0)),
                        ("moved_pct".to_owned(), Value::Float(100.0)),
                        ("by_rule".to_owned(), Value::Object(Vec::new())),
                        ("pinned_by_class".to_owned(), Value::Object(Vec::new())),
                    ]),
                ),
                ("overlay".to_owned(), Value::Str(ov_id.to_string())),
                ("changed_files".to_owned(), Value::Array(changed_files)),
                (
                    "phases".to_owned(),
                    Value::Object(vec![
                        (
                            "survey".to_owned(),
                            Value::Object(vec![
                                ("wall_ns".to_owned(), Value::Int(1_000_000)),
                                ("peak_rss_max".to_owned(), Value::Int(1024)),
                                ("peak_rss_sum".to_owned(), Value::Int(1024)),
                            ]),
                        ),
                        (
                            "plan".to_owned(),
                            Value::Object(vec![
                                ("wall_ns".to_owned(), Value::Int(1_000_000)),
                                ("peak_rss_max".to_owned(), Value::Int(1024)),
                                ("peak_rss_sum".to_owned(), Value::Int(1024)),
                            ]),
                        ),
                        (
                            "apply".to_owned(),
                            Value::Object(vec![
                                ("wall_ns".to_owned(), Value::Int(1_000_000)),
                                ("peak_rss_max".to_owned(), Value::Int(0)),
                                ("peak_rss_sum".to_owned(), Value::Int(0)),
                            ]),
                        ),
                        (
                            "coordinator".to_owned(),
                            Value::Object(vec![
                                ("wall_ns".to_owned(), Value::Int(2_000_000)),
                                ("peak_rss_max".to_owned(), Value::Int(1024)),
                                ("peak_rss_sum".to_owned(), Value::Int(1024)),
                            ]),
                        ),
                    ]),
                ),
                (
                    "rounds".to_owned(),
                    Value::Array(vec![Value::Object(vec![
                        ("round".to_owned(), Value::Int(1)),
                        ("stop_reason".to_owned(), Value::Str("refusal_free".to_owned())),
                        ("stay_not_honoured".to_owned(), Value::Int(0)),
                        ("movers".to_owned(), Value::Int(1)),
                        ("stayers".to_owned(), Value::Int(0)),
                        ("stay_seeds_by_rule".to_owned(), Value::Object(Vec::new())),
                        ("sites_by_reason".to_owned(), Value::Object(Vec::new())),
                        ("pin_none_by_reason".to_owned(), Value::Object(Vec::new())),
                        ("pin_none_files".to_owned(), Value::Int(0)),
                        ("pins_per_use".to_owned(), Value::Int(0)),
                        ("pins_hf_only".to_owned(), Value::Int(0)),
                        ("hf_roots".to_owned(), Value::Int(0)),
                    ])]),
                ),
                ("units".to_owned(), Value::Array(units_json)),
            ]);
            write_atomic(&summary_path, json::write_pretty(&summary).unwrap().as_bytes());
            drop(tokens);
            drop(store);
        }
        (Some("parse"), _) => {
            let store = Store::open(&store_dir, Access::Exclusive).unwrap();
            let pid = store.publish_plan(&plan.to_bytes()).unwrap();
            let run_path = publish_dummy_run(&store, pid, &obs_ids, Phase::Map, 0);
            println!("plan {pid}");
            println!("run {}", run_path.display());
            let _ = std::io::stdout().flush();
            drop(store);
        }
        (Some("verify"), _) => {
            let store = Store::open(&store_dir, Access::Exclusive).unwrap();
            let verify_plan = Digest::from_hex(flag_value(&args, "--plan").unwrap()).unwrap();
            let round: u64 = flag_value(&args, "--round").unwrap().parse().unwrap();
            let ov_hex = flag_value(&args, "--overlay").unwrap();
            let decl_path = PathBuf::from(flag_value(&args, "--declared").unwrap());
            let decl_bytes = fs::read(&decl_path).unwrap();
            let (_, decl_id) = Declared::from_bytes_with_id(&decl_bytes).unwrap();
            let run_path = publish_dummy_run(&store, verify_plan, &obs_ids, Phase::Verify, round);
            let report_path = PathBuf::from(flag_value(&args, "--report").unwrap());
            let obs_hexes: Vec<Value> =
                obs_ids.iter().map(|id| Value::Str(id.to_string())).collect();
            let n_obs = i128::try_from(obs_ids.len()).unwrap();
            let report = Value::Object(vec![
                ("report".to_owned(), Value::Str("slip.verify.v1".to_owned())),
                ("verdict".to_owned(), Value::Str("verified".to_owned())),
                ("plan".to_owned(), Value::Str(verify_plan.to_string())),
                ("round".to_owned(), Value::Int(i128::from(round))),
                ("overlay".to_owned(), Value::Str(ov_hex.to_owned())),
                ("declared".to_owned(), Value::Str(decl_id.to_string())),
                ("run".to_owned(), Value::Str(run_path.display().to_string())),
                ("selected_observers".to_owned(), Value::Array(obs_hexes.clone())),
                ("accepting_observers".to_owned(), Value::Array(obs_hexes)),
                ("run_wide_failure".to_owned(), Value::Bool(false)),
                (
                    "observers".to_owned(),
                    Value::Object(vec![
                        ("plan".to_owned(), Value::Int(n_obs)),
                        ("selected".to_owned(), Value::Int(n_obs)),
                        ("verified".to_owned(), Value::Int(n_obs)),
                        ("unchanged".to_owned(), Value::Int(0)),
                    ]),
                ),
                ("not_verified".to_owned(), Value::Array(Vec::new())),
            ]);
            write_atomic(&report_path, json::write_pretty(&report).unwrap().as_bytes());
            println!("run {}", run_path.display());
            let _ = std::io::stdout().flush();
            drop(store);
        }
        other => panic!("unexpected stand-in slip invocation: {other:?} ({args:?})"),
    }
}

fn proc_alive(pid: u32) -> bool {
    let stat = format!("/proc/{pid}/stat");
    let Ok(text) = fs::read_to_string(stat) else { return false };
    let Some((_, rest)) = text.rsplit_once(')') else { return false };
    rest.split_whitespace().next() != Some("Z")
}

fn wait_for_ready(ready_file: &Path, child: &mut std::process::Child) -> Vec<String> {
    let start = Instant::now();
    loop {
        if let Ok(text) = fs::read_to_string(ready_file) {
            let lines: Vec<String> = text.lines().map(ToOwned::to_owned).collect();
            if lines.len() >= 2 {
                return lines;
            }
        }
        if let Ok(Some(status)) = child.try_wait() {
            panic!("xtask exited ({status}) before ready file appeared");
        }
        assert!(start.elapsed() < DEADLINE, "timed out waiting for ready file");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn send_signal(pid: u32, sig: i32) {
    let flag = match sig {
        2 => "-INT",
        15 => "-TERM",
        _ => panic!("unsupported test signal {sig}"),
    };
    let status = Command::new(kill_bin())
        .args([flag, &pid.to_string()])
        .status()
        .expect("send signal to xtask");
    assert!(status.success(), "kill {flag} {pid} failed: {status}");
}

fn run_stopped_scenario(name: &str, mode: &str, sig: i32) {
    let f = CorpusStopFixture::new(name);
    let mut cmd = f.xtask_cmd(&f.standin_slip, mode);
    let mut xtask = cmd.spawn().expect("spawn xtask corpus target run");
    let xtask_pid = xtask.id();

    let lines = wait_for_ready(&f.ready_file, &mut xtask);
    let slip_pid: u32 = lines[0].parse().unwrap();
    let worker_pid: u32 = lines[1].parse().unwrap();
    let store_dir = PathBuf::from(&lines[2]);
    let rounds_dir = lines.get(3).filter(|s| !s.is_empty()).map(PathBuf::from);

    // Confirm tokens are genuinely checked out and the store lock is held before stopping.
    assert_eq!(
        jobserver::status(&f.fifo).unwrap(),
        POOL_TOKENS - 2,
        "expected 2 pool tokens checked out before signal"
    );
    assert!(store_dir.join("lock").exists(), "expected exclusive store lock before signal");
    assert!(proc_alive(slip_pid), "expected stand-in slip {slip_pid} alive before signal");
    assert!(proc_alive(worker_pid), "expected worker {worker_pid} alive before signal");

    send_signal(xtask_pid, sig);
    let out = xtask.wait_with_output().expect("wait xtask");
    let stderr = String::from_utf8_lossy(&out.stderr);
    let expected_code = 128 + sig;
    assert_eq!(
        out.status.code(),
        Some(expected_code),
        "expected exit code {expected_code}, got {:?}\nstderr:\n{stderr}",
        out.status
    );
    let sig_name = if sig == 2 { "SIGINT" } else { "SIGTERM" };
    let expected_line = format!("xtask corpus: run stopped by {sig_name} (signal {sig})");
    assert!(
        stderr.contains(&expected_line),
        "missing stopped line `{expected_line}` in stderr:\n{stderr}"
    );

    // Zero orphans: both slip coordinator and its worker must be gone.
    let gone_deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < gone_deadline && (proc_alive(slip_pid) || proc_alive(worker_pid)) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!proc_alive(slip_pid), "orphan slip coordinator {slip_pid} survived {sig_name}");
    assert!(!proc_alive(worker_pid), "orphan worker {worker_pid} survived {sig_name}");

    // Every jobserver token is back in the private FIFO (implicit token never written).
    assert_eq!(
        jobserver::status(&f.fifo).unwrap(),
        POOL_TOKENS,
        "jobserver FIFO leaked or duplicated tokens after {sig_name}"
    );

    // Store lock is free: a second exclusive open succeeds immediately.
    assert!(!store_dir.join("lock").exists(), "<store>/lock was not released");
    let reopened = Store::open(&store_dir, Access::Exclusive)
        .expect("a second run on the same store must acquire the exclusive lock");
    drop(reopened);

    // Checkpoints written so far remain intact and valid JSON; no bogus error history row.
    if let Some(dir) = rounds_dir {
        let cp_bytes = fs::read(dir.join("round-1.json")).expect("round-1.json preserved");
        let parsed = json::parse(&cp_bytes).expect("round-1.json is valid JSON");
        assert!(parsed.get("round").is_some(), "round-1.json missing `round` field");
    }
    let history_files: Vec<_> = fs::read_dir(&f.history)
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
        .collect();
    assert!(
        history_files.is_empty(),
        "stopped run must not append a bogus error row to history: {history_files:?}"
    );
}

#[test]
fn wp524_corpus_target_run_sigterm_mid_plan_stops_group_returns_tokens_and_frees_lock() {
    run_stopped_scenario("wp524-sigterm-mid-plan", "hold-mid-plan", 15);
}

#[test]
fn wp524_corpus_target_run_sigterm_mid_judge_stops_group_returns_tokens_and_frees_lock() {
    run_stopped_scenario("wp524-sigterm-mid-judge", "hold-mid-judge", 15);
}

#[test]
fn wp524_corpus_target_run_sigint_twin_stops_group_returns_tokens_and_frees_lock() {
    run_stopped_scenario("wp524-sigint-mid-plan", "hold-mid-plan", 2);
}

/// Kills the unbounded-wait mutant on the real `xtask` binary: a stubborn child
/// that traps `SIGTERM` (and spawns a grandchild) is escalated to `SIGKILL`
/// after `SLIP_CORPUS_STOP_GRACE_MS` with a diagnostic line on stderr.
#[test]
fn wp524_corpus_target_run_stubborn_child_escalates_to_sigkill_after_bound() {
    let f = CorpusStopFixture::new("wp524-stubborn-sigkill");
    let stubborn = write_stubborn_slip(&f.fx.root);
    let mut cmd = f.xtask_cmd(&stubborn, "stubborn");
    cmd.env(STOP_GRACE_MS_ENV, "300");
    let mut xtask = cmd.spawn().expect("spawn xtask with stubborn slip");
    let xtask_pid = xtask.id();

    let lines = wait_for_ready(&f.ready_file, &mut xtask);
    let leader_pid: u32 = lines[0].parse().unwrap();
    let grandchild_pid: u32 = lines[1].parse().unwrap();

    let started = Instant::now();
    send_signal(xtask_pid, 15);
    let out = xtask.wait_with_output().expect("wait xtask");
    let elapsed = started.elapsed();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(143), "expected exit 143, stderr:\n{stderr}");
    assert!(
        elapsed < Duration::from_secs(5),
        "stubborn child escalation exceeded bound: took {elapsed:?}\nstderr:\n{stderr}"
    );
    assert!(
        stderr.contains("sent SIGKILL to process group"),
        "missing SIGKILL escalation line on stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("xtask corpus: run stopped by SIGTERM (signal 15)"),
        "missing stopped line on stderr:\n{stderr}"
    );
    let gone_deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < gone_deadline && (proc_alive(leader_pid) || proc_alive(grandchild_pid)) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!proc_alive(leader_pid), "stubborn leader {leader_pid} survived SIGKILL");
    assert!(!proc_alive(grandchild_pid), "stubborn grandchild {grandchild_pid} survived SIGKILL");
    assert_eq!(jobserver::status(&f.fifo).unwrap(), POOL_TOKENS);
}

/// Wait deterministically until `expected` stand-in `clang++-19` processes have
/// atomically published their `pid.<p>` files (each containing `<pid>\n<grandchild>\n`).
fn wait_for_clang_holds(
    hold_dir: &Path,
    expected: usize,
    child: &mut std::process::Child,
) -> Vec<(u32, u32)> {
    let start = Instant::now();
    loop {
        let mut pids = Vec::new();
        if let Ok(rd) = fs::read_dir(hold_dir) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with("pid.")
                    && !entry.path().extension().is_some_and(|ext| ext.eq_ignore_ascii_case("tmp"))
                    && let Ok(text) = fs::read_to_string(entry.path())
                {
                    let mut ls = text.lines();
                    if let (Some(a), Some(b)) = (ls.next(), ls.next())
                        && let (Ok(p), Ok(g)) = (a.parse::<u32>(), b.parse::<u32>())
                    {
                        pids.push((p, g));
                    }
                }
            }
        }
        if pids.len() >= expected {
            return pids;
        }
        if let Ok(Some(status)) = child.try_wait() {
            panic!("xtask exited ({status}) before {expected} clang holds appeared");
        }
        assert!(start.elapsed() < DEADLINE, "timed out waiting for {expected} clang holds");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Stopping `xtask corpus target run` mid-clang-judge (while `xtask` itself holds
/// a real jobserver FIFO token for the 2nd parallel clang child) forwards `SIGTERM`
/// to both clang process groups, leaves zero orphans, leaves the jobserver FIFO
/// whole, and prints the stopped line with exit code 143.
///
/// Note: killing the `signals::release_all()` mutant without thread drop is pinned
/// directly by `crates/slip_exec/tests/signals.rs::wp524_forwarding_returns_held_tokens_without_drop`.
#[test]
fn wp524_corpus_target_run_sigterm_mid_clang_returns_xtask_tokens() {
    let f = CorpusStopFixture::new("wp524-sigterm-mid-clang");
    let hold_dir = f.fx.root.join("clang-hold");
    fs::create_dir_all(&hold_dir).unwrap();
    let mut cmd = f.xtask_cmd(&f.standin_slip, "normal");
    let mut xtask = cmd.spawn().expect("spawn xtask mid-clang");
    let xtask_pid = xtask.id();

    let held = wait_for_clang_holds(&hold_dir, 2, &mut xtask);
    // 2 parallel clang workers in `xtask` = 1 implicit token + 1 real FIFO token.
    assert_eq!(
        jobserver::status(&f.fifo).unwrap(),
        POOL_TOKENS - 1,
        "expected xtask itself to hold 1 real FIFO token across 2 parallel clang workers"
    );
    for &(p, g) in &held {
        assert!(proc_alive(p), "expected clang {p} alive before SIGTERM");
        assert!(proc_alive(g), "expected clang grandchild {g} alive before SIGTERM");
    }

    send_signal(xtask_pid, 15);
    let out = xtask.wait_with_output().expect("wait xtask");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(143), "expected exit 143, stderr:\n{stderr}");
    assert!(
        stderr.contains("xtask corpus: run stopped by SIGTERM (signal 15)"),
        "missing stopped line on stderr:\n{stderr}"
    );

    let gone_deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < gone_deadline
        && held.iter().any(|&(p, g)| proc_alive(p) || proc_alive(g))
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    for &(p, g) in &held {
        assert!(!proc_alive(p), "orphan clang {p} survived SIGTERM");
        assert!(!proc_alive(g), "orphan clang grandchild {g} survived SIGTERM");
    }
    assert_eq!(
        jobserver::status(&f.fifo).unwrap(),
        POOL_TOKENS,
        "xtask leaked its own jobserver FIFO token on SIGTERM mid-clang"
    );
    let history_files: Vec<_> = fs::read_dir(&f.history)
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
        .collect();
    assert!(
        history_files.is_empty(),
        "stopped run must not append a bogus error row to history: {history_files:?}"
    );
}

/// Normal run: completes cleanly with identical deterministic outputs (patch,
/// VFS overlay, and result JSON minus timing/path/host fields) and full
/// jobserver token pool.
#[test]
fn wp524_corpus_target_run_normal_run_outputs_unchanged_and_pool_whole() {
    let f = CorpusStopFixture::new("wp524-normal-run");
    let out = f.xtask_cmd(&f.standin_slip, "normal").output().expect("run xtask normal");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "normal run failed ({}):\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status
    );
    assert!(stdout.contains("step migrate: done (1 round(s), refusal_free"), "stdout:\n{stdout}");
    assert!(stdout.contains("step clang: done (2 unit(s))"), "stdout:\n{stdout}");
    assert!(stdout.contains("step verify: done"), "stdout:\n{stdout}");
    assert_eq!(
        jobserver::status(&f.fifo).unwrap(),
        POOL_TOKENS,
        "normal run must return every jobserver token"
    );

    // Pin kept output files (`final.patch`, `vfs.json`, and result JSON) against
    // fixed golden expectations from the base behaviour (WP-524 F5).
    let kept_dirs: Vec<PathBuf> =
        stdout.lines().filter_map(|l| l.strip_prefix("kept ").map(PathBuf::from)).collect();
    let migrate_work = kept_dirs
        .iter()
        .find(|d| d.join("final.patch").is_file() && d.join("vfs.json").is_file())
        .unwrap_or_else(|| panic!("expected kept migrate work dir in stdout:\n{stdout}"));
    assert_eq!(
        fs::read(migrate_work.join("final.patch")).unwrap(),
        b"",
        "final.patch must match base golden"
    );

    let vfs = json::parse(&fs::read(migrate_work.join("vfs.json")).unwrap()).unwrap();
    assert_eq!(vfs.get("version"), Some(&Value::Int(0)));
    assert_eq!(vfs.get("case-sensitive"), Some(&Value::Str("true".to_owned())));
    assert_eq!(vfs.get("use-external-names"), Some(&Value::Bool(false)));
    let roots = vfs.get("roots").and_then(Value::as_array).unwrap();
    assert_eq!(roots.len(), 1);
    let contents = roots[0].get("contents").and_then(Value::as_array).unwrap();
    let mut vfs_names: Vec<&str> =
        contents.iter().filter_map(|e| e.get("name").and_then(Value::as_str)).collect();
    vfs_names.sort_unstable();
    assert_eq!(vfs_names, vec!["sample.cpp", "sample2.cpp"]);

    let history_file = f.history.join("lib-ir-slice.jsonl");
    let hist_text = fs::read_to_string(&history_file)
        .unwrap_or_else(|e| panic!("missing history {}: {e}", history_file.display()));
    let hist_lines: Vec<&str> = hist_text.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(hist_lines.len(), 1, "expected 1 history record: {hist_text}");
    let mut rec = json::parse(hist_lines[0].as_bytes()).unwrap();
    if let Value::Object(fields) = &mut rec {
        fields.retain(|(k, _)| {
            !matches!(
                k.as_str(),
                "wall_ns"
                    | "peak_rss"
                    | "peak_rss_max"
                    | "peak_rss_sum"
                    | "date"
                    | "commit"
                    | "kiln_pin"
                    | "slip_digest"
            )
        });
        for (k, v) in fields.iter_mut() {
            if k == "judge"
                && let Value::Object(jf) = v
            {
                jf.retain(|(jk, _)| jk != "wall_s");
            }
        }
    }
    let expected = json::parse(
        br#"{
          "target": "lib-ir-slice",
          "rounds": 1,
          "stop_reason": "refusal_free",
          "plan_state": "complete",
          "clang_failed": 0,
          "s8_units": 0,
          "line_directives": null,
          "line_shifting_edits": null,
          "ft1_unbound_pattern_fallback": 0,
          "status": "ok",
          "blocked_by_fold": 0,
          "totals": {
            "total": 2,
            "wrong": 0,
            "broken": 0,
            "frozen": 0,
            "verified": 2,
            "verified_by_outcome": 0,
            "refused": 0,
            "verify_rejected": 0,
            "clang_rejected": 0,
            "unchanged": 0,
            "unchanged_ownership": 0,
            "unchanged_not_checked": 0,
            "indeterminate": 0
          },
          "judged": 2,
          "judged_by_outcome": 0,
          "wrong_by_outcome": 0,
          "top_causes": [],
          "unobserved_count": 0,
          "unread_owned_headers_count": 0,
          "movers": 0,
          "stayers": 1,
          "moved_pct": 0.0,
          "stay_seeds_by_rule": {},
          "pins_added": 0,
          "pin_budget": 0,
          "pins_over_budget": false,
          "movers_round1": 0,
          "movers_final": 0,
          "loss": 0,
          "stay_seeds_round1": {},
          "sites_round1": {},
          "floor": {},
          "floor_sites": 0,
          "floor_files": 0,
          "pins_per_use": [0],
          "pins_hf_only": [0],
          "hf_roots": [0],
          "macro_held": 0,
          "macro_pin_none": 0,
          "macro_pin_none_by_reason": {},
          "macro_edited_t1": 0,
          "macro_edited_t2": 0,
          "kept_held": 0,
          "kept_via": 0,
          "kept_held_0": 0,
          "verify_causes": { "causes": [], "not_waived": [] },
          "verify_blame": { "classes": [], "overlay_read": [] },
          "closed_world": true,
          "from": "llvm",
          "to": "mason",
          "selection": {
            "owned": ["src/llvm/include/llvm/IR", "src/llvm/lib/IR"],
            "readonly": [],
            "rebuilt": ["build"],
            "only": ["llvm/lib/IR/"],
            "max_rounds": 8,
            "closed_world": true,
            "target_tests": [],
            "excluded": []
          },
          "judge": {
            "build": "not_built",
            "link": "not_built",
            "met": false,
            "targets": [],
            "build_errors": [],
            "undefined_symbols": [],
            "cpu_s": null
          },
          "met": false
        }"#,
    )
    .unwrap();
    assert_eq!(rec, expected, "normal-run history/result JSON must match base golden");
}

/// Stopping `xtask corpus target run` while it is building `slip` (`--slip`
/// omitted, so `slip_run::build_slip_release` spawns `CARGO`) must forward
/// `SIGTERM` to the build process group and leave no orphan (WP-524 F2).
#[test]
fn wp524_stop_during_slip_build_leaves_no_orphan() {
    let f = CorpusStopFixture::new("wp524-build-orphan");
    let cargo = f.fx.root.join("standin-cargo");
    write_exec(
        &cargo,
        &format!(
            "#!/bin/sh\nsleep 60 &\ng=$!\ntmp=\"${{{STANDIN_READY_ENV}}}.tmp\"\n\
             printf '%s\\n%s\\n' \"$$\" \"$g\" > \"$tmp\"\nmv \"$tmp\" \"${{{STANDIN_READY_ENV}}}\"\nwait\n"
        ),
    );
    let mut cmd = Command::new(xtask_bin());
    cmd.args([
        "corpus",
        "target",
        "run",
        "lib-ir-slice",
        "--history-dir",
        &f.history.display().to_string(),
        "--keep",
        "-j",
        "3",
    ])
    .env("SLIP_CORPUS_DIR", &f.corpora)
    .env("MAKEFLAGS", format!("-j --jobserver-auth=fifo:{}", f.fifo.display()))
    .env("PATH", f.path_env())
    .env("CARGO", &cargo)
    .env(STANDIN_READY_ENV, &f.ready_file)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    let mut xtask = cmd.spawn().unwrap();
    let lines = wait_for_ready(&f.ready_file, &mut xtask);
    let build_pid: u32 = lines[0].parse().unwrap();
    let grandchild: u32 = lines[1].parse().unwrap();
    send_signal(xtask.id(), 15);
    let status = xtask.wait().unwrap();
    let gone_deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < gone_deadline && (proc_alive(build_pid) || proc_alive(grandchild)) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let orphan = proc_alive(build_pid) || proc_alive(grandchild);
    let _ = Command::new(kill_bin())
        .args(["-KILL", &build_pid.to_string(), &grandchild.to_string()])
        .status();
    assert_eq!(status.code(), Some(143));
    assert!(
        !orphan,
        "the slip build ({build_pid}, grandchild {grandchild}) survived the stop as an orphan"
    );
}

/// Stopping `xtask corpus fetch` while `corpus::run_logged` is running a build
/// or clone command must forward `SIGTERM` to its process group and leave no
/// orphan (WP-524 F2).
#[test]
fn wp524_stop_during_run_logged_leaves_no_orphan() {
    let f = CorpusStopFixture::new("wp524-run-logged-orphan");
    let git_bin = f.bin_dir.join("git");
    write_exec(
        &git_bin,
        &format!(
            "#!/bin/sh\nsleep 60 &\ng=$!\ntmp=\"${{{STANDIN_READY_ENV}}}.tmp\"\n\
             printf '%s\\n%s\\n' \"$$\" \"$g\" > \"$tmp\"\nmv \"$tmp\" \"${{{STANDIN_READY_ENV}}}\"\nwait\n"
        ),
    );
    // Remove existing src dir so `xtask corpus fetch llvm` enters `run_logged`.
    let layout = Layout::new(&f.corpora, "llvm");
    let _ = fs::remove_dir_all(&layout.src);

    let mut cmd = Command::new(xtask_bin());
    cmd.args(["corpus", "fetch", "llvm"])
        .env("SLIP_CORPUS_DIR", &f.corpora)
        .env("PATH", f.path_env())
        .env(STANDIN_READY_ENV, &f.ready_file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut xtask = cmd.spawn().unwrap();
    let lines = wait_for_ready(&f.ready_file, &mut xtask);
    let child_pid: u32 = lines[0].parse().unwrap();
    let grandchild: u32 = lines[1].parse().unwrap();
    send_signal(xtask.id(), 15);
    let status = xtask.wait().unwrap();
    let gone_deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < gone_deadline && (proc_alive(child_pid) || proc_alive(grandchild)) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let orphan = proc_alive(child_pid) || proc_alive(grandchild);
    let _ = Command::new(kill_bin())
        .args(["-KILL", &child_pid.to_string(), &grandchild.to_string()])
        .status();
    assert_eq!(status.code(), Some(143));
    assert!(
        !orphan,
        "run_logged child ({child_pid}, grandchild {grandchild}) survived the stop as an orphan"
    );
}

/// Stopping `xtask corpus target run` mid-clang-judge with more queued units
/// than `-j` (6 units, `-j 2`) must start no further clang processes once the
/// stop begins and print no `step clang: done` line (WP-524 F3).
#[test]
fn wp524_mid_clang_stop_with_queued_units_starts_no_further_work() {
    let f = CorpusStopFixture::new_with_units("wp524-mid-clang-queued", 6);
    let hold_dir = f.fx.root.join("clang-hold");
    let starts_dir = f.fx.root.join("clang-starts");
    fs::create_dir_all(&hold_dir).unwrap();
    fs::create_dir_all(&starts_dir).unwrap();

    let mut cmd = Command::new(xtask_bin());
    cmd.args([
        "corpus",
        "target",
        "run",
        "lib-ir-slice",
        "--history-dir",
        &f.history.display().to_string(),
        "--keep",
        "--slip",
        &f.standin_slip.display().to_string(),
        "-j",
        "2",
    ])
    .env("SLIP_CORPUS_DIR", &f.corpora)
    .env("MAKEFLAGS", format!("-j --jobserver-auth=fifo:{}", f.fifo.display()))
    .env("PATH", f.path_env())
    .env(STANDIN_MODE_ENV, "normal")
    .env(STANDIN_READY_ENV, &f.ready_file)
    .env(STANDIN_STAGE_ENV, &f.stage)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());

    let mut xtask = cmd.spawn().expect("spawn xtask mid-clang queued");
    let held = wait_for_clang_holds(&hold_dir, 2, &mut xtask);
    send_signal(xtask.id(), 15);
    let out = xtask.wait_with_output().expect("wait xtask");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(143),
        "expected exit 143:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        !stdout.contains("step clang: done"),
        "stopped mid-clang run must not print step clang: done:\n{stdout}"
    );
    let starts: Vec<_> = fs::read_dir(&starts_dir).unwrap().flatten().collect();
    assert_eq!(
        starts.len(),
        2,
        "no further clang process may start after SIGTERM (saw {} starts)",
        starts.len()
    );
    let gone_deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < gone_deadline
        && held.iter().any(|&(p, g)| proc_alive(p) || proc_alive(g))
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    for &(p, g) in &held {
        assert!(!proc_alive(p), "orphan clang {p} survived SIGTERM");
        assert!(!proc_alive(g), "orphan clang grandchild {g} survived SIGTERM");
    }
    assert_eq!(
        jobserver::status(&f.fifo).unwrap(),
        POOL_TOKENS,
        "pool must be whole after mid-clang stop with queued units"
    );
}
