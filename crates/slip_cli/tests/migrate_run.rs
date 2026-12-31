//! Permanent integration tests for hidden harness-only `slip migrate run`
//! (`docs/wp/WP-272.md`, `spec/migrate.md` §9 N-D2).
//!
//! Verifies with the real `slip` executable (`CARGO_BIN_EXE_slip`) and real
//! `clang++` (no mocking):
//! - N-D2 gate refuses `slip migrate run` without `SLIP_HARNESS=1` (with args,
//!   without args, and with `SLIP_HARNESS=0`), naming `N-D2` in stderr.
//! - `slip migrate run` is absent from `slip --help` and `slip migrate --help`.
//! - `--write` is rejected cleanly both with and without `SLIP_HARNESS=1`.
//! - Multi-round pin loop runs survey -> fold -> plan -> reduce -> pin -> round 2,
//!   writes per-round JSON records, unified patch, clang VFS overlay JSON, `DECL`
//!   container, and run summary JSON without mutating any source file.
//! - End-to-end 5-TU fixture corpus exercising all five real outcomes against
//!   real `slip migrate run`, real `clang++ -fsyntax-only -ivfsoverlay`, and real
//!   `slip verify --overlay`:
//!   `verified`, `unchanged`, `refused`, `clang_rejected`, and `verify_rejected`.
//! - `--max-rounds 1` stops after round 1 with `stop_reason == "max_rounds"`.

#[path = "../../../tests/common/built.rs"]
mod built;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use slip_exec::store::{Access, Object, Store};
use slip_model::declared::Declared;
use slip_model::hash::content_digest;
use slip_model::json::{self, Value};
use slip_model::migrate::{BasisRoot, StaySetPart, local_unit_key};
use slip_model::overlay::{Overlay, OverlaySpan};
use slip_model::{Digest, Phase, RunRecord};

fn test_root(name: &str) -> case_scratch::Scratch {
    case_scratch::Scratch::in_test_root_or_temp(&format!("slip-cli-wp272-{name}"))
        .unwrap()
        .canonicalized()
        .unwrap()
}

fn slip_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_slip"))
}

fn write_cdb(dir: &Path, compiler: &Path, files: &[&str]) -> PathBuf {
    write_cdb_standard(dir, compiler, files, "c++20")
}

fn write_cdb_standard(dir: &Path, compiler: &Path, files: &[&str], standard: &str) -> PathBuf {
    let dir_s = dir.to_string_lossy();
    let cc = compiler.to_string_lossy();
    let mut entries = Vec::new();
    for f in files {
        let abs = format!("{dir_s}/{f}");
        entries.push(format!(
            "  {{\"directory\": \"{dir_s}\", \"file\": \"{abs}\", \"arguments\": [\"{cc}\", \"-std={standard}\", \"-I{dir_s}\", \"-c\", \"{abs}\"]}}"
        ));
    }
    let db = dir.join("compile_commands.json");
    fs::write(&db, format!("[\n{}\n]\n", entries.join(",\n"))).unwrap();
    db
}

/// Runs `slip`. A test whose image the comparison of the compiled programs
/// refuses says so before, see `migrate_run/refused.rs`.
fn run_slip_env(args: &[OsString], harness: Option<&str>) -> (i32, String, String) {
    run_slip_switched(args, harness, None)
}

/// The same with the trial switch of WP-827 set to `friend_lines`.
fn run_slip_switched(
    args: &[OsString],
    harness: Option<&str>,
    friend_lines: Option<&str>,
) -> (i32, String, String) {
    let args = &back_out::given(&one_pass::given(args));
    refused::run(args, |args| run_slip_once(args, harness, friend_lines))
}

fn run_slip_once(
    args: &[OsString],
    harness: Option<&str>,
    friend_lines: Option<&str>,
) -> (i32, String, String) {
    let mut cmd = proc::program(slip_bin());
    cmd.args(run_progress::given(args));
    cmd.env_remove("SLIP_HARNESS");
    // The refusal-chain census is off unless a test turns it on
    // (`migrate_run/requal_chains.rs`).
    cmd.env_remove("SLIP_REQUAL_CENSUS");
    // So is the trial switch (`migrate_run/wp827_friend_lines.rs`).
    cmd.env_remove("SLIP_TRIAL_FRIEND_LINES");
    if let Some(v) = friend_lines {
        cmd.env("SLIP_TRIAL_FRIEND_LINES", v);
    }
    // So is the cross-check of WP-1004.
    cmd.env_remove("SLIP_S2_LINKAGE_CHECK");
    if let Some(v) = harness {
        cmd.env("SLIP_HARNESS", v);
    }
    let out = cmd.output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn os(items: &[&str]) -> Vec<OsString> {
    items.iter().map(OsString::from).collect()
}

fn get_field<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    let Value::Object(entries) = v else { return None };
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn get_str<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    match get_field(v, key) {
        Some(Value::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn get_u64(v: &Value, key: &str) -> Option<u64> {
    match get_field(v, key) {
        Some(Value::Int(n)) => u64::try_from(*n).ok(),
        _ => None,
    }
}

fn clang_runs_fixture(main: &Path, program: &Path, vfs: Option<&Path>) -> i32 {
    clang_runs_standard("c++20", main, program, vfs)
}

fn clang_runs_standard(standard: &str, main: &Path, program: &Path, vfs: Option<&Path>) -> i32 {
    let mut clang = oracle::oracle().link();
    clang.arg(format!("-std={standard}"));
    if let Some(vfs) = vfs {
        clang.arg("-ivfsoverlay").arg(vfs);
    }
    let output = clang.arg(main).arg("-o").arg(program).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    proc::program(program).status().unwrap().code().unwrap()
}

/// Both entry points use the actual final fold's stayers. In particular,
/// a specialization or hidden friend must be in the fold rather than just
/// happening to survive because another declaration was already kept.
#[allow(clippy::too_many_lines, reason = "compares two CLI writers and judges both images")]
fn wp322_declared_cover(
    name: &str,
    header: &str,
    main: &str,
    policy: &str,
    owner_names: &[&str],
    wrong_image: (&str, &str, i32),
) {
    let root = test_root(name);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("h.h"), header).unwrap();
    fs::write(src.join("main.cpp"), main).unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["main.cpp"]);
    let policy_path = root.join("policy");
    fs::write(&policy_path, policy).unwrap();
    let store_path = root.join("migrate-store");
    let summary = root.join("summary.json");
    let declared = root.join("declared.decl");
    let vfs = root.join("vfs.json");
    let pairs = |args: &mut Vec<OsString>, pairs: &[(&str, &Path)]| {
        for (flag, path) in pairs {
            args.push((*flag).into());
            args.push((*path).into());
        }
    };
    let mut run = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    pairs(
        &mut run,
        &[
            ("--db", &cdb),
            ("--owned", &src),
            ("--policy", &policy_path),
            ("--store", &store_path),
            ("--summary", &summary),
            ("--declared", &declared),
            ("--vfs", &vfs),
        ],
    );
    let (code, out, err) = run_slip_env(&run, Some("1"));
    assert_eq!(code, 0, "migrate: out={out} err={err}");
    let summary = json::parse(&fs::read(summary).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"));
    let plan = get_str(&summary, "plan").unwrap();
    let rounds = get_u64(&summary, "rounds_run").unwrap();
    let basis =
        BasisRoot::from_bytes(&fs::read(store_path.join(format!("basis.{rounds}"))).unwrap())
            .unwrap();
    let stayers = root.join("stayers.txt");
    let overlay = get_str(&summary, "overlay").unwrap();
    {
        let store = Store::open(&store_path, Access::Shared).unwrap();
        let stays =
            StaySetPart::from_bytes(&store.read_blob(&basis.stay_set).unwrap().unwrap()).unwrap();
        let unit_ids =
            stays.kept.iter().copied().chain(
                stays.local_kept.iter().map(|local| local_unit_key(&local.key, &local.file)),
            );
        let mut lines = String::from("relocate [namespace] legacy => :: acme\n");
        for id in unit_ids {
            writeln!(lines, "stayer @{id}").unwrap();
        }
        fs::write(&stayers, lines).unwrap();
    }
    let explicit = root.join("explicit.decl");
    let mut declare = os(&["declare", "--plan", plan]);
    pairs(
        &mut declare,
        &[("--store", &store_path), ("--owned", &src), ("--from", &stayers), ("--out", &explicit)],
    );
    let (code, out, err) = run_slip_env(&declare, None);
    assert_eq!(code, 0, "declare: out={out} err={err}");
    for name in owner_names {
        assert!(
            out.lines()
                .any(|l| l.starts_with("stayer ") && l.ends_with(" owner") && l.contains(name)),
            "no owner cover for {name}: {out}"
        );
    }
    assert!(out.lines().all(|l| !l.ends_with(" unfit")), "{out}");
    let kept = |p| Declared::from_bytes(&fs::read(p).unwrap()).unwrap().kept().to_vec();
    assert_eq!(kept(&declared), kept(&explicit));

    let verify_store = root.join("verify-store");
    let mut parse = os(&["parse", "-j", "1"]);
    pairs(&mut parse, &[("--db", &cdb), ("--store", &verify_store), ("--owned", &src)]);
    let (code, out, err) = run_slip_env(&parse, None);
    assert_eq!(code, 0, "parse: out={out} err={err}");
    let verify_plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim();
    let verify = |id: &str, round| {
        {
            let migrate = Store::open(&store_path, Access::Shared).unwrap();
            let verify = Store::open(&verify_store, Access::Exclusive).unwrap();
            let bytes = migrate
                .read_object(Object::Overlay, &Digest::from_hex(id).unwrap())
                .unwrap()
                .unwrap();
            for file in Overlay::from_bytes(&bytes).unwrap().files {
                if file.post.content != file.pre.content {
                    let blob = migrate.read_blob(&file.post.content).unwrap().unwrap();
                    verify.publish_blob(&blob).unwrap();
                }
            }
            verify.publish_object(Object::Overlay, &bytes).unwrap();
        }
        let mut args =
            os(&["verify", "--plan", verify_plan, "--overlay", id, "-j", "1", "--round"]);
        args.push(round);
        pairs(&mut args, &[("--store", &verify_store), ("--declared", &declared)]);
        run_slip_env(&args, None)
    };
    let program = root.join("bin");
    assert_eq!(clang_runs_fixture(&src.join("main.cpp"), &program, None), 0);
    assert_eq!(clang_runs_fixture(&src.join("main.cpp"), &program, Some(&vfs)), 0);
    let (code, out, err) = verify(overlay, "1".into());
    assert_eq!(code, 0, "verify: out={out} err={err}");
    assert!(out.lines().any(|line| line == "observer verified 1"), "{out}");
    assert!(out.lines().any(|line| line == "verdict verified"), "{out}");

    let (old, new, expected) = wrong_image;
    assert_eq!(old.len(), new.len(), "keep the overlay's span coordinates");
    let wrong = root.join("wrong");
    fs::create_dir(&wrong).unwrap();
    let wrong_overlay = {
        let store = Store::open(&store_path, Access::Exclusive).unwrap();
        let bytes = store
            .read_object(Object::Overlay, &Digest::from_hex(overlay).unwrap())
            .unwrap()
            .unwrap();
        let mut edited = Overlay::from_bytes(&bytes).unwrap();
        let header = edited.find(src.join("h.h").as_os_str().as_bytes()).unwrap();
        for file in &edited.files {
            let path = PathBuf::from(OsString::from_vec(file.path.clone()));
            let content = store.read_blob(&file.post.content).unwrap().unwrap();
            fs::write(wrong.join(path.file_name().unwrap()), content).unwrap();
        }
        let changed = fs::read_to_string(wrong.join("h.h")).unwrap();
        assert_eq!(changed.matches(old).count(), 1, "{changed}");
        let pre_lo = fs::read_to_string(src.join("h.h")).unwrap().find(old).unwrap() as u64;
        let post_lo = changed.find(old).unwrap() as u64;
        let changed = changed.replacen(old, new, 1);
        fs::write(wrong.join("h.h"), &changed).unwrap();
        let changed_header = &mut edited.files[header];
        changed_header.post.content = store.publish_blob(changed.as_bytes()).unwrap();
        changed_header.spans.push(OverlaySpan {
            pre_lo,
            pre_hi: pre_lo + old.len() as u64,
            post_lo,
            post_hi: post_lo + new.len() as u64,
        });
        changed_header.spans.sort_unstable();
        if !wrong.join("main.cpp").exists() {
            fs::copy(src.join("main.cpp"), wrong.join("main.cpp")).unwrap();
        }
        store.publish_object(Object::Overlay, &edited.to_bytes()).unwrap()
    };
    assert_eq!(clang_runs_fixture(&wrong.join("main.cpp"), &program, None), expected);
    let (code, out, err) = verify(&wrong_overlay.to_string(), "2".into());
    assert_eq!(code, 1, "wrong verify: out={out} err={err}");
    assert!(
        out.lines()
            .any(|line| line.starts_with("finding changed ")
                && line.contains("legacy::Info<int>::v")),
        "{out}"
    );
}

#[test]
fn wp322_covers_specializations_and_hidden_friends_under_their_owners() {
    wp322_declared_cover(
        "cover-owners",
        "#pragma once
namespace legacy {
template<class T> struct Info { static int v() { return 0; } };
template<> struct Info<int> { static int v() { return 1; } };
struct S { int x; friend bool operator==(S a, S b) { return a.x == b.x; } };
static int helper() { return 0; }
inline int mv1() { return 2; }
template<class T> struct Exp { T v; Exp(T x) : v(x) {} ~Exp<T>() {} };
template<class T, class E = void> struct DefaultInfo { static int v() { return 0; } };
template<> struct DefaultInfo<short> { static int v() { return (1); } };
template<class T> struct R { T x; friend bool operator==(R a, R b) { return a.x == b.x; } friend int get(R a) { return 2; } };
template<class T> struct Ref { const T *p; Ref(const T &o) : p(&o) {} };
template<class T> Ref(const T &) -> Ref<T>;
inline int mv2() { return 3; }
}",
        "#include \"h.h\"
int main() {
    legacy::S a{1}, b{1};
    int plain = legacy::Info<int>::v() + legacy::Info<char>::v() + (a == b) + legacy::helper() + legacy::mv1();
    legacy::Exp<int> e(1); legacy::R<int> ra{1}, rb{1}; char c = 'c'; legacy::Ref r(c);
    int templated = e.v + legacy::DefaultInfo<short>::v() + legacy::DefaultInfo<int>::v()
        + (ra == rb) + get(ra) + (*r.p == 'c') + legacy::mv2();
    if (templated != 9) return 1;
    return plain - 4;
}\n",
        "stay legacy::Info\nstay legacy::S\nstay legacy::helper\n\
         stay legacy::Exp\nstay legacy::DefaultInfo\nstay legacy::R\nstay legacy::Ref\n",
        &[
            "legacy::Info<int>",
            "legacy::DefaultInfo<short, void>",
            "legacy::R::friend legacy::get",
            "legacy::R::friend legacy::operator==",
            "<deduction guide for Ref><char>",
        ],
        ("return 1;", "return 8;", 7),
    );
}

#[test]
fn migrate_run_refuses_without_harness_env_and_names_nd2() {
    for harness in [None, Some(""), Some("0"), Some("true")] {
        let (code, _out, err) = run_slip_env(&os(&["migrate", "run"]), harness);
        assert_eq!(code, 3, "expected status 3 for SLIP_HARNESS={harness:?}, stderr={err}");
        assert!(
            err.contains("N-D2"),
            "error must explicitly name N-D2 for SLIP_HARNESS={harness:?}, got: {err}"
        );
        assert!(err.contains("SLIP_HARNESS=1"), "error must name SLIP_HARNESS=1, got: {err}");
    }

    // Also with valid-looking flags: gate fires before running anything.
    let (code, _out, err) = run_slip_env(
        &os(&[
            "migrate",
            "run",
            "--db",
            "/nonexistent",
            "--from",
            "a",
            "--to",
            "b",
            "--owned",
            "/nonexistent",
        ]),
        None,
    );
    assert_eq!(code, 3);
    assert!(err.contains("N-D2"), "stderr={err}");
}

#[test]
fn migrate_run_is_hidden_from_help() {
    let (code, out, err) = run_slip_env(&os(&["--help"]), None);
    assert_eq!(code, 0, "stderr={err}");
    assert!(
        !out.contains("migrate run"),
        "`slip --help` must not mention hidden `migrate run`: {out}"
    );
    assert!(
        !err.contains("migrate run"),
        "`slip --help` stderr must not mention hidden `migrate run`: {err}"
    );

    let (code, out, err) = run_slip_env(&os(&["migrate", "--help"]), Some("1"));
    assert_ne!(code, 0);
    assert!(
        !out.contains("migrate run") && !err.contains("migrate run"),
        "`slip migrate --help` must not mention hidden `migrate run`: out={out} err={err}"
    );
}

#[test]
fn migrate_run_rejects_write_flag() {
    let (code, _out, err) = run_slip_env(
        &os(&[
            "migrate", "run", "--db", "cdb.json", "--from", "legacy", "--to", "acme", "--owned",
            "src", "--write",
        ]),
        Some("1"),
    );
    assert_eq!(code, 2, "expected usage error status 2 for --write, stderr={err}");
    assert!(err.contains("--write"), "stderr should reject --write: {err}");
}

#[test]
#[allow(clippy::too_many_lines, reason = "end-to-end 5-outcome real slip + clang + verify test")]
fn migrate_run_five_outcome_fixture_end_to_end_with_real_clang_and_verify() {
    let root = test_root("five-outcomes");
    let src = root.join("src");
    let dep = src.join("dep");
    let migrate_store = root.join("migrate-store");
    let verify_store = root.join("verify-store");
    let rounds_dir = root.join("rounds");
    let patch_path = root.join("final.patch");
    let vfs_path = root.join("vfs.json");
    let decl_path = root.join("declared.decl");
    let summary_path = root.join("summary.json");
    let report_path = root.join("verify-report.json");
    fs::create_dir_all(&dep).unwrap();

    // Read-only dependency header keeping `legacy::dep_anchor` in `legacy`.
    let dep_keep = dep.join("keep.h");
    fs::write(
        &dep_keep,
        "#pragma once\nnamespace legacy { inline namespace v1 { int dep_anchor(); } }\n",
    )
    .unwrap();

    // 1. `verified`: clean rename, clang accepts & verify accepts. With the
    //    requalifier (WP-249) this includes the shape that was `verify_rejected`
    //    before it: `using namespace legacy;` (still compiling, since `dep/keep.h`
    //    declares `namespace legacy`) would resolve `vr_pick(0)` to `::vr_pick(long)`;
    //    the requalifier spells it `::acme::vr_pick(0)`, which verify accepts.
    let ok_tu = src.join("ok_tu.cpp");
    fs::write(
        &ok_tu,
        "#include \"dep/keep.h\"\nnamespace legacy {\nint ok_fn() { return 1; }\n}\n\
         int vr_pick(long) { return 10; }\nnamespace legacy {\nint vr_pick(int) { return 20; }\n}\n\
         int vr_caller() {\n  using namespace legacy;\n  return vr_pick(0);\n}\n",
    )
    .unwrap();

    // 2. `unchanged`: unrelated namespace, untouched with no refusal.
    let unchanged_tu = src.join("unchanged_tu.cpp");
    fs::write(&unchanged_tu, "namespace other {\nint untouched() { return 2; }\n}\n").unwrap();

    // 3. `refused`: Mixed root (read-only stayer `dep_anchor` + owned mover `local_mover`)
    //    whose stayer needs a cut through an inline namespace. P-open refuses it
    //    with `stay_not_honoured` in round 1. Round 2 pins the mover and leaves
    //    the source unedited with its refusal history.
    let refused_tu = src.join("refused_tu.cpp");
    fs::write(
        &refused_tu,
        "#include \"dep/keep.h\"\nnamespace legacy {\ninline namespace v1 { int dep_anchor(); }\nint local_mover() { return 3; }\n}\n",
    )
    .unwrap();

    // 4. `clang_rejected`: P13 moves the owned class template, leaving its
    //    read-only member definition behind. Clang rejects the new image.
    let clang_rej_def = dep.join("clang-rejected-impl.h");
    fs::write(
        &clang_rej_def,
        "namespace legacy { template<class T> int CrClass<T>::get() { return 7; } }\n",
    )
    .unwrap();
    let clang_rej_tu = src.join("clang_rejected_tu.cpp");
    fs::write(
        &clang_rej_tu,
        "namespace legacy { template<class T> struct CrClass { int get(); }; }\n\
         #include \"dep/clang-rejected-impl.h\"\n\
         int cr_caller() { return legacy::CrClass<int>{}.get(); }\n",
    )
    .unwrap();

    // 5. The old WP-328 rejection now compiles with WP-329's certified
    //    unrooted declarator. Verify still detects the directive whose target is
    //    an alias of the split namespace. The alias alone was the rejected change
    //    here until it was accepted (`alias_targets.rs`), so the directive was added.
    let lookup = src.join("lookup.h");
    let visibility = dep.join("visibility.h");
    let policy = root.join("policy");
    fs::write(
        &lookup,
        "#pragma once\n\
         template<class T> struct Box { T value; };\n\
         namespace legacy {\n\
         int outside() { return 0; }\n\
         int stays() { return 0; }\n\
         namespace vfs {\n\
         int moving() { return 0; }\n\
         Box<int> f();\n\
         }\n\
         namespace route = vfs;\n\
         namespace app { using namespace route; }\n\
         }\n",
    )
    .unwrap();
    fs::write(&visibility, "using namespace legacy;\n").unwrap();
    fs::write(&policy, "stay legacy::vfs::f\nstay legacy::stays\n").unwrap();
    let certified_tu = src.join("certified_tu.cpp");
    fs::write(
        &certified_tu,
        "#include \"lookup.h\"\n#include \"dep/visibility.h\"\n\
         Box<int> route::f() { return {7}; }\n\
         int cr_caller() { return route::f().value - 7 + stays(); }\n",
    )
    .unwrap();

    // 6. `verify_rejected`: the two-view ADL arrival (design 227r §0.4 P4, pending
    //    WP-196; `relocate_render`'s `adl_hold_rv_p6`): a dependency's `acme` has a
    //    using-declaration of `ext::ops::operator|`, so once `S` moves into `acme`
    //    its member initializer's `ext::ex | ext::ey` finds that operator by ADL
    //    instead of the built-in one. Clang accepts (exit 0), verify catches
    //    `mismatch`.
    fs::write(
        dep.join("acme.h"),
        "#pragma once\nnamespace ext { enum E : unsigned { ex = 1, ey = 2 }; \
         namespace ops { constexpr E operator|(E, E) { return E(0); } } }\n\
         namespace acme { using ::ext::ops::operator|; }\n",
    )
    .unwrap();
    let verify_rej_tu = src.join("verify_rejected_tu.cpp");
    fs::write(
        &verify_rej_tu,
        "#include \"dep/acme.h\"\n\
         namespace legacy { struct S { unsigned v = unsigned(ext::ex | ext::ey) - 3u; }; }\n\
         int vr_caller() { return int(legacy::S{}.v); }\n",
    )
    .unwrap();

    // Record pre-image hashes to prove source tree is strictly untouched.
    let tracked_files = [
        &dep_keep,
        &lookup,
        &visibility,
        &ok_tu,
        &unchanged_tu,
        &refused_tu,
        &clang_rej_def,
        &clang_rej_tu,
        &certified_tu,
        &verify_rej_tu,
    ];
    let pre_hashes: Vec<Digest> =
        tracked_files.iter().map(|p| content_digest(&fs::read(p).unwrap())).collect();

    let clangxx = oracle::oracle();
    let cdb = write_cdb(
        &src,
        clangxx.as_command_word(),
        &[
            "ok_tu.cpp",
            "unchanged_tu.cpp",
            "refused_tu.cpp",
            "clang_rejected_tu.cpp",
            "certified_tu.cpp",
            "verify_rejected_tu.cpp",
        ],
    );

    let (code, stdout, stderr) = run_slip_env(
        &[
            "migrate".into(),
            "run".into(),
            "--db".into(),
            cdb.clone().into(),
            "--from".into(),
            "legacy".into(),
            "--to".into(),
            "acme".into(),
            "--owned".into(),
            src.clone().into(),
            "--readonly".into(),
            dep.clone().into(),
            "--policy".into(),
            policy.into(),
            "--store".into(),
            migrate_store.clone().into(),
            "--max-rounds".into(),
            "4".into(),
            "--patch".into(),
            patch_path.clone().into(),
            "--vfs".into(),
            vfs_path.clone().into(),
            "--declared".into(),
            decl_path.clone().into(),
            "--rounds-dir".into(),
            rounds_dir.clone().into(),
            "--summary".into(),
            summary_path.clone().into(),
            "--relative-to".into(),
            src.clone().into(),
            "-j".into(),
            "1".into(),
        ],
        Some("1"),
    );
    assert_eq!(code, 0, "slip migrate run failed:\nstdout={stdout}\nstderr={stderr}");

    // Source tree must remain byte-for-byte identical.
    for (p, pre) in tracked_files.iter().zip(&pre_hashes) {
        let post = content_digest(&fs::read(p).unwrap());
        assert_eq!(*pre, post, "source file {} was mutated!", p.display());
    }

    // Round 1 refuses `stay_not_honoured` and pins. Round 2 reaches the publication gate.
    assert!(rounds_dir.join("round-1.json").is_file());
    assert!(rounds_dir.join("round-2.json").is_file());
    let r1 = json::parse(&fs::read(rounds_dir.join("round-1.json")).unwrap()).unwrap();
    let r2 = json::parse(&fs::read(rounds_dir.join("round-2.json")).unwrap()).unwrap();
    assert_eq!(get_str(&r1, "stop_reason"), Some("continue"));
    assert!(
        get_u64(&r1, "stay_not_honoured").unwrap_or(0) >= 1,
        "round 1 should record stay_not_honoured: {r1:?}"
    );
    assert!(get_u64(&r1, "pins_added").unwrap_or(0) >= 1);
    // WP-249: the requalifier writes the reroot the survey proposes, so nothing is
    // unemitted and round 2 is refusal-free (it was `rq_unemitted` before it).
    // WP-474: the gate can name legacy::route for certified_tu.cpp.
    // Try that pin first. Its alias still points into the split namespace
    // in round 3, so the reader joins the two already frozen in round 2.
    assert_eq!(get_str(&r2, "stop_reason"), Some("continue"));
    assert_eq!(get_u64(&r2, "stay_not_honoured"), Some(0));
    let gate = get_field(&r2, "publication").expect("round 2's stop was gated");
    let Some(Value::Array(rejected)) = get_field(gate, "rejected") else { panic!("{gate:?}") };
    let mut rejected: Vec<_> = rejected
        .iter()
        .map(|row| get_str(row, "main").unwrap().rsplit('/').next().unwrap())
        .collect();
    rejected.sort_unstable();
    assert_eq!(rejected, ["certified_tu.cpp", "clang_rejected_tu.cpp", "verify_rejected_tu.cpp"]);
    assert_eq!(get_u64(gate, "frozen_added"), Some(2), "{gate:?}");
    assert_eq!(get_u64(gate, "pins_added"), Some(1), "{gate:?}");
    assert_eq!(get_u64(gate, "nomination_only"), Some(0), "{gate:?}");
    let r3 = json::parse(&fs::read(rounds_dir.join("round-3.json")).unwrap()).unwrap();
    assert_eq!(get_str(&r3, "stop_reason"), Some("continue"));
    let gate = get_field(&r3, "publication").expect("round 3's stop was gated");
    let Some(Value::Array(rejected)) = get_field(gate, "rejected") else { panic!("{gate:?}") };
    assert_eq!(rejected.len(), 1);
    assert!(get_str(&rejected[0], "main").unwrap().ends_with("/certified_tu.cpp"));
    assert_eq!(get_u64(gate, "frozen_added"), Some(1));
    let r4 = json::parse(&fs::read(rounds_dir.join("round-4.json")).unwrap()).unwrap();
    assert_eq!(get_str(&r4, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(&r4, "movers"), Some(2));
    assert_eq!(get_u64(&r4, "stayers"), Some(8));
    let gate = get_field(&r4, "publication").expect("round 4's stop was gated");
    assert_eq!(get_field(gate, "rejected"), Some(&Value::Array(vec![])), "{gate:?}");
    // WP-295 (conv-plan-2 §2): round 1's H-F root is its one refused site, and the
    // pin it offers is H-F's alone; round 2 refuses nothing.
    assert_eq!(site_fields(&r1), site_fields_of(&[("stay_not_honoured", 1)], &[], 0, [0, 1, 1]));
    assert_eq!(site_fields(&r2), site_fields_of(&[], &[], 0, [0, 0, 0]));

    // Patch and VFS overlay were written in exact expected formats.
    let patch_text = fs::read_to_string(&patch_path).unwrap();
    assert!(patch_text.contains("ok_tu.cpp"), "patch={patch_text}");
    assert!(patch_text.contains("acme"), "patch={patch_text}");
    assert!(!patch_text.contains("unchanged_tu.cpp"), "patch={patch_text}");
    assert!(!patch_text.contains("refused_tu.cpp"), "patch={patch_text}");
    // The frozen units keep their text.
    assert!(!patch_text.contains("+Box<int> legacy::vfs::f()"), "patch={patch_text}");
    for frozen in ["certified_tu.cpp", "clang_rejected_tu.cpp", "verify_rejected_tu.cpp"] {
        assert!(!patch_text.contains(frozen), "{frozen}: patch={patch_text}");
    }

    let vfs_val = json::parse(&fs::read(&vfs_path).unwrap()).unwrap();
    assert_eq!(get_u64(&vfs_val, "version"), Some(0));

    let summary = json::parse(&fs::read(&summary_path).unwrap()).unwrap();
    assert_eq!(get_u64(&summary, "rounds_run"), Some(4));
    let Some(Value::Array(frozen)) = get_field(&summary, "frozen_observers") else {
        panic!("{summary:?}")
    };
    let third = get_field(&r3, "publication").unwrap();
    let withdrawn = get_field(third, "pins_withdrawn").unwrap().as_array().unwrap();
    let [Value::Str(key)] = withdrawn else { panic!("{third:?}") };
    assert_eq!(get_u64(&r3, "pins_total"), get_u64(&r1, "pins_total"));
    let pins = fs::read_to_string(migrate_store.join("pins-explain.2")).unwrap();
    assert!(
        pins.contains(&format!(
            "adopted\t{key}\tverify_rejected\tsource=verify_gate\tsubject={key}\t"
        )),
        "{pins}"
    );
    assert_eq!(frozen.len(), 3, "{summary:?}");
    assert!(frozen.iter().all(|row| get_str(row, "cause") == Some("verify_rejected")));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(get_field(&summary, "ft1_unbound_pattern_fallback").is_none());
    let ov_hex = get_str(&summary, "overlay").expect("accepted overlay digest");
    let ov_id = Digest::from_hex(ov_hex).unwrap();

    // Verify `refused_tu.cpp` recorded `stay_not_honoured` and `edited == false`,
    // while `unchanged_tu.cpp` recorded no refusals and `edited == false`.
    let Value::Array(units) = get_field(&summary, "units").unwrap() else {
        panic!("summary missing units");
    };
    let find_unit = |suffix: &str| -> &Value {
        units
            .iter()
            .find(|u| get_str(u, "main_path").is_some_and(|p| p.ends_with(suffix)))
            .unwrap_or_else(|| panic!("unit {suffix} not found in summary"))
    };
    assert!(units.iter().all(|u| get_str(u, "round0_status") == Some("ok")));
    assert_eq!(get_field(find_unit("ok_tu.cpp"), "edited"), Some(&Value::Bool(true)));
    assert_eq!(get_field(find_unit("unchanged_tu.cpp"), "edited"), Some(&Value::Bool(false)));
    assert_eq!(get_field(find_unit("refused_tu.cpp"), "edited"), Some(&Value::Bool(false)));
    for frozen in ["certified_tu.cpp", "clang_rejected_tu.cpp", "verify_rejected_tu.cpp"] {
        let unit = find_unit(frozen);
        assert_eq!(get_field(unit, "edited"), Some(&Value::Bool(false)), "{unit:?}");
        assert_eq!(get_field(unit, "frozen"), Some(&Value::Bool(true)), "{unit:?}");
    }
    assert!(
        !strs(find_unit("certified_tu.cpp"), "final_refusal_reasons")
            .iter()
            .any(|reason| reason == "rq_unemitted")
    );
    let Some(Value::Array(rq_rounds)) = get_field(find_unit("certified_tu.cpp"), "round_evidence")
    else {
        panic!("missing requalification evidence");
    };
    let last = &rq_rounds[1];
    assert_eq!(get_u64(get_field(last, "rq_emitted").unwrap(), "spell_s"), Some(2));
    assert_eq!(get_u64(get_field(last, "rq_dropped").unwrap(), "spell_s"), None);
    let Some(Value::Array(rq_rounds)) =
        get_field(find_unit("clang_rejected_tu.cpp"), "round_evidence")
    else {
        panic!("missing requalification evidence for the rejected image");
    };
    let last = &rq_rounds[1];
    assert_eq!(get_u64(get_field(last, "rq_emitted").unwrap(), "reroot"), Some(1));
    assert_eq!(get_u64(get_field(last, "rq_dropped").unwrap(), "reroot"), None);

    let Value::Array(ref_reasons) =
        get_field(find_unit("refused_tu.cpp"), "refusal_reasons").unwrap()
    else {
        panic!("missing refusal_reasons");
    };
    assert!(
        ref_reasons.iter().any(|v| v == &Value::Str("stay_not_honoured".to_owned())),
        "refused_tu should record stay_not_honoured: {ref_reasons:?}"
    );
    let Value::Array(unch_reasons) =
        get_field(find_unit("unchanged_tu.cpp"), "refusal_reasons").unwrap()
    else {
        panic!("missing refusal_reasons");
    };
    assert!(unch_reasons.is_empty(), "unchanged_tu must have no refusals: {unch_reasons:?}");

    // Judge edited units with real `clang++ -fsyntax-only -ivfsoverlay`.
    let clang_check = |tu: &Path, post: bool| {
        let mut cmd = clangxx.compile();
        cmd.args(["-std=c++20", "-fsyntax-only"]).arg(format!("-I{}", src.display()));
        if post {
            cmd.arg("-ivfsoverlay").arg(&vfs_path);
        }
        let output = cmd.arg(tu).output().unwrap();
        (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
    };
    // WP-250: the published image compiles in every unit; the one Clang
    // rejected before is frozen.
    for tu in [&ok_tu, &unchanged_tu, &refused_tu, &certified_tu, &verify_rej_tu, &clang_rej_tu] {
        let (status, diagnostic) = clang_check(tu, true);
        assert_eq!(status, Some(0), "{}: {diagnostic}", tu.display());
    }

    // Parse and verify the edited observers. The migration survey already
    // checked the unedited pre-images.
    let (p_code, p_out, p_err) = run_slip_env(
        &[
            "parse".into(),
            "--db".into(),
            cdb.clone().into(),
            "--store".into(),
            verify_store.clone().into(),
            "--owned".into(),
            src.clone().into(),
            "--readonly".into(),
            dep.clone().into(),
            "--only".into(),
            "ok_tu.cpp".into(),
            "--only".into(),
            "certified_tu.cpp".into(),
            "-j".into(),
            "1".into(),
        ],
        None,
    );
    assert_eq!(p_code, 0, "slip parse failed: out={p_out} err={p_err}");
    let plan_line = p_out
        .lines()
        .find_map(|l| l.strip_prefix("plan "))
        .expect("plan line from slip parse")
        .trim()
        .to_owned();

    // Copy OVLY + post blobs from migrate_store into verify_store.
    {
        let mstore = Store::open(&migrate_store, Access::Shared).unwrap();
        let ov_bytes = mstore.read_object(Object::Overlay, &ov_id).unwrap().unwrap();
        let ov = Overlay::from_bytes(&ov_bytes).unwrap();
        let vstore = Store::open(&verify_store, Access::Exclusive).unwrap();
        for f in &ov.files {
            if f.post.content != f.pre.content {
                let blob = mstore.read_blob(&f.post.content).unwrap().unwrap();
                vstore.publish_blob(&blob).unwrap();
            }
        }
        vstore.publish_object(Object::Overlay, &ov_bytes).unwrap();
    }

    let Some(Value::Array(units)) = get_field(&summary, "units") else {
        panic!("missing summary units")
    };
    let ids: Vec<_> = units
        .iter()
        .filter(|unit| get_field(unit, "edited") == Some(&Value::Bool(true)))
        .map(|unit| get_str(unit, "observer").unwrap())
        .collect();
    let selection = root.join("verify-observers");
    fs::write(&selection, ids.join("\n")).unwrap();

    let (v_code, v_out, v_err) = run_slip_env(
        &[
            "verify".into(),
            "--plan".into(),
            plan_line.into(),
            "--round".into(),
            "1".into(),
            "--store".into(),
            verify_store.clone().into(),
            "--declared".into(),
            decl_path.clone().into(),
            "--overlay".into(),
            ov_id.to_string().into(),
            "--findings".into(),
            "100000".into(),
            "--locate".into(),
            "16".into(),
            "--harness-selection".into(),
            selection.into(),
            "--report".into(),
            report_path.clone().into(),
            "-j".into(),
            "1".into(),
        ],
        Some("1"),
    );
    assert_eq!(v_code, 0, "expected verified (exit 0): out={v_out} err={v_err}");

    let rep = json::parse(&fs::read(&report_path).unwrap()).unwrap();
    assert_eq!(strs(&rep, "selected_observers"), ids);
    assert_eq!(
        strs(&rep, "accepting_observers"),
        [get_str(find_unit("ok_tu.cpp"), "observer").unwrap()]
    );
    // WP-255: the one edited observer verifies; the alias reader is frozen.
    assert_eq!(get_u64(get_field(&rep, "observers").unwrap(), "selected"), Some(1));
    assert_eq!(get_field(&rep, "not_verified"), Some(&Value::Array(vec![])), "{rep:?}");
}

#[test]
fn wp464_migrate_run_checks_flatten_i4() {
    let root = test_root("wp464-i4");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let source = "namespace legacy { int f() { return 1; } }\nint g() { return legacy::f(); }\n";
    fs::write(src.join("a.cpp"), source).unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["a.cpp"]);
    let summary = root.join("summary.json");
    let mut args = os(&[
        "migrate",
        "run",
        "--assert-flatten-i4",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
    ]);
    for (flag, value) in [
        ("--patch", root.join("change.patch")),
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--store", root.join("store")),
        ("--rounds-dir", root.join("rounds")),
        ("--summary", summary.clone()),
        ("--vfs", root.join("vfs.json")),
    ] {
        args.extend([flag.into(), value.into()]);
    }
    let (status, stdout, stderr) = run_slip_env(&args, Some("1"));
    assert_eq!(status, 0, "{stdout} {stderr}");
    let result = json::parse(&fs::read(summary).unwrap()).unwrap();
    assert_eq!(get_field(unit(&result, "a.cpp"), "final_map_failed"), Some(&Value::Bool(false)));
    assert!(fs::read_to_string(root.join("change.patch")).unwrap().contains("acme"));
    assert_eq!(fs::read_to_string(src.join("a.cpp")).unwrap(), source);
}

#[test]
fn migrate_run_respects_max_rounds_cap() {
    let root = test_root("max-rounds");
    let src = root.join("src");
    let dep = src.join("dep");
    let store = root.join("store");
    let rounds_dir = root.join("rounds");
    let summary_path = root.join("summary.json");
    fs::create_dir_all(&dep).unwrap();

    fs::write(
        dep.join("keep.h"),
        "#pragma once\nnamespace legacy { inline namespace v1 { int dep_anchor(); } }\n",
    )
    .unwrap();
    // The stayer needs a cut through an inline namespace, which P-open refuses.
    // The first round pins the mover and the cap stops before the cure.
    fs::write(
        src.join("mixed.cpp"),
        "#include \"dep/keep.h\"\nnamespace legacy {\ninline namespace v1 { int dep_anchor(); }\nint local_mover() { return 1; }\n}\n",
    )
    .unwrap();
    let clangxx = oracle::oracle();
    let cdb = write_cdb(&src, clangxx.as_command_word(), &["mixed.cpp"]);

    let (code, stdout, stderr) = run_slip_env(
        &[
            "migrate".into(),
            "run".into(),
            "--db".into(),
            cdb.into(),
            "--from".into(),
            "legacy".into(),
            "--to".into(),
            "acme".into(),
            "--owned".into(),
            src.clone().into(),
            "--readonly".into(),
            dep.into(),
            "--store".into(),
            store.into(),
            "--max-rounds".into(),
            "1".into(),
            "--rounds-dir".into(),
            rounds_dir.clone().into(),
            "--summary".into(),
            summary_path.clone().into(),
            "-j".into(),
            "1".into(),
        ],
        Some("1"),
    );
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    let summary = json::parse(&fs::read(&summary_path).unwrap()).unwrap();
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1));
    assert_eq!(get_str(&summary, "stop_reason"), Some("max_rounds"));
    assert!(rounds_dir.join("round-1.json").is_file());
    assert!(!rounds_dir.join("round-2.json").is_file());
}

fn strs(v: &Value, key: &str) -> Vec<String> {
    match get_field(v, key) {
        Some(Value::Array(xs)) => xs
            .iter()
            .filter_map(|x| if let Value::Str(s) = x { Some(s.clone()) } else { None })
            .collect(),
        _ => Vec::new(),
    }
}

fn run_migrate(
    root: &Path,
    src: &Path,
    files: &[&str],
    policy: Option<&str>,
    max_rounds: Option<u64>,
) -> Value {
    let cdb = write_cdb(src, oracle::oracle().as_command_word(), files);
    run_migrate_plan(root, src, "--db", cdb.as_os_str(), &[], policy, max_rounds)
}

fn run_migrate_plan(
    root: &Path,
    src: &Path,
    source_flag: &str,
    source: &std::ffi::OsStr,
    only: &[&str],
    policy: Option<&str>,
    max_rounds: Option<u64>,
) -> Value {
    let summary = root.join("summary.json");
    let mut args = os(&["migrate", "run", source_flag]);
    args.push(source.into());
    for file in only {
        args.extend(os(&["--only", file]));
    }
    for a in ["--from", "legacy", "--to", "acme"] {
        args.push(a.into());
    }
    let excluded_cpp = !only.is_empty()
        && fs::read_dir(src).unwrap().any(|entry| {
            let p = entry.unwrap().path();
            p.extension().and_then(|e| e.to_str()) == Some("cpp")
                && p.file_name().and_then(|n| n.to_str()).is_some_and(|name| !only.contains(&name))
        });
    if excluded_cpp {
        let mut owned: Vec<PathBuf> = fs::read_dir(src)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| {
                p.extension().and_then(|e| e.to_str()) != Some("cpp")
                    || p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|name| only.contains(&name))
            })
            .collect();
        owned.sort();
        for p in owned {
            args.push("--owned".into());
            args.push(p.into());
        }
    } else {
        args.push("--owned".into());
        args.push(src.into());
    }
    args.push("--store".into());
    args.push(root.join("store").into());
    args.push("--rounds-dir".into());
    args.push(root.join("rounds").into());
    args.push("--summary".into());
    args.push(summary.clone().into());
    args.push("--vfs".into());
    args.push(root.join("vfs.json").into());
    args.push("-j".into());
    args.push("1".into());
    if let Some(p) = policy {
        let pf = root.join("policy.txt");
        fs::write(&pf, p).unwrap();
        args.push("--policy".into());
        args.push(pf.into());
    }
    if let Some(max_rounds) = max_rounds {
        args.push("--max-rounds".into());
        args.push(max_rounds.to_string().into());
    }
    let out = proc::program(env!("CARGO_BIN_EXE_slip"))
        .args(&args)
        .env("SLIP_HARNESS", "1")
        .output()
        .unwrap();
    let so = String::from_utf8_lossy(&out.stdout);
    let se = String::from_utf8_lossy(&out.stderr);
    eprintln!("status={:?}\nstdout={so}\nstderr={se}", out.status);
    assert!(out.status.success(), "migrate run failed");
    json::parse(&fs::read(&summary).unwrap()).unwrap()
}

fn unit<'a>(summary: &'a Value, suffix: &str) -> &'a Value {
    let Some(Value::Array(units)) = get_field(summary, "units") else { panic!("no units") };
    units
        .iter()
        .find(|u| matches!(get_field(u, "main_path"), Some(Value::Str(p)) if p.ends_with(suffix)))
        .unwrap_or_else(|| panic!("no unit {suffix}"))
}

#[test]
fn failed_round_map_can_finish_after_its_freeze() {
    let root = test_root("s1");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    // relocate_refusals::sf_b2_nested_opening_read_under_two_views_fails_closed:
    // b.cpp's round-1 map fails closed with `unplanned_refusal` at sub.h:3:1.
    fs::write(
        src.join("sub.h"),
        "namespace sub {\ninline int f() { return 1; }\ninline int s() { return 2; }\n}\n",
    )
    .unwrap();
    fs::write(
        src.join("a.cpp"),
        "namespace legacy {\n#include \"sub.h\"\n}\nint ua() { return legacy::sub::f(); }\n",
    )
    .unwrap();
    fs::write(
        src.join("b.cpp"),
        "namespace legacy {\nnamespace w {\n#include \"sub.h\"\n}\n}\nint ub() { return legacy::w::sub::f(); }\n",
    )
    .unwrap();
    let policy = Some("stay legacy::sub::s()\n");
    let summary = run_migrate(&root, &src, &["a.cpp", "b.cpp"], policy, None);
    let rounds = get_field(&summary, "rounds").unwrap();
    let Value::Array(rs) = rounds else { panic!() };
    let unparsed_any =
        rs.iter().any(|r| matches!(get_field(r, "unparsed"), Some(Value::Int(n)) if *n > 0));
    let b = unit(&summary, "/b.cpp");
    assert!(unparsed_any, "precondition: b.cpp failed its round-N map");
    assert!(strs(b, "refusal_reasons").iter().any(|reason| reason == "unplanned_refusal"));
    assert_eq!(get_u64(&rs[0], "frozen_added"), Some(1));
    assert!(rs.iter().all(|r| get_field(r, "basis_verified") == Some(&Value::Bool(true))));
    let Some(Value::Array(evidence)) = get_field(b, "round_evidence") else {
        panic!("missing evidence")
    };
    assert!(
        evidence
            .iter()
            .filter_map(|round| get_str(round, "map_failure"))
            .any(|message| message.contains("include_split"))
    );
    assert_eq!(get_field(b, "frozen"), Some(&Value::Bool(true)));
    assert_eq!(get_u64(b, "frozen_round"), Some(2));

    // The first pin repairs b.cpp's map. A further pin takes the loop to
    // round three, where b.cpp remains frozen despite both maps succeeding.
    assert_eq!(get_u64(&summary, "rounds_run"), Some(3));
    assert_eq!(get_str(&summary, "plan_state"), Some("partial"));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    for round in &rs[1..] {
        assert_eq!(get_u64(round, "unparsed"), Some(0));
        assert_eq!(get_u64(round, "frozen_total"), Some(1));
        assert_eq!(get_u64(round, "s8_units"), Some(1));
    }
    assert_eq!(get_field(b, "final_map_failed"), Some(&Value::Bool(false)));
    let a = unit(&summary, "/a.cpp");
    assert_eq!(strs(a, "refusal_reasons"), ["stay_not_honoured"]);
    assert_eq!(get_field(a, "final_refusal_reasons"), Some(&Value::Array(vec![])));
    assert_eq!(get_field(a, "final_map_failed"), Some(&Value::Bool(false)));

    let same_plan = std::ffi::OsStr::new(get_str(&summary, "plan").unwrap());
    let capped = run_migrate_plan(&root, &src, "--plan", same_plan, &[], policy, Some(1));
    assert_eq!(get_u64(&capped, "rounds_run"), Some(1));
    assert_eq!(get_str(&capped, "stop_reason"), Some("map_incomplete"));
    assert!(assert_unpublished(&capped, "map_incomplete") > 0);
    let b = unit(&capped, "/b.cpp");
    assert_eq!(get_field(b, "final_map_failed"), Some(&Value::Bool(true)));
    assert_eq!(get_field(b, "frozen"), Some(&Value::Bool(false)));
    assert!(strs(b, "final_refusal_reasons").iter().any(|reason| reason == "unplanned_refusal"));
    let a = unit(&capped, "/a.cpp");
    assert_eq!(strs(a, "final_refusal_reasons"), ["stay_not_honoured"]);
}

const DESIGN_11_INSTANTIATION_STAYS: &str =
    "stay legacy::cl::before\nstay legacy::cl::Box\nstay legacy::cl::after\n";

fn design_11_instantiation_files(root: &Path) -> PathBuf {
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(
        src.join("declarations.h"),
        "namespace legacy {\nnamespace cl {\nint before() { return 0; }\n\
         template<class T> struct Box { T value; };\nextern template class Box<int>;\n\
         int after() { return 0; }\nint sibling() { return 0; }\n}\n\
         int unrelated() { return 0; }\n}\n",
    )
    .unwrap();
    fs::write(
        src.join("definition.cpp"),
        "#include \"declarations.h\"\n\
         namespace legacy { namespace cl { template class Box<int>; } }\n\
         int main() { return legacy::cl::Box<int>{legacy::unrelated()}.value; }\n",
    )
    .unwrap();
    src
}

struct InstantiationReaders {
    root: case_scratch::Scratch,
    src: PathBuf,
    db: PathBuf,
    store_lock: std::sync::Mutex<()>,
}

fn instantiation_readers() -> &'static InstantiationReaders {
    static READERS: std::sync::OnceLock<InstantiationReaders> = std::sync::OnceLock::new();
    READERS.get_or_init(|| {
        let root = test_root("design-11-instantiation-control");
        let src = design_11_instantiation_files(&root);
        fs::write(src.join("second.cpp"), "#include \"definition.cpp\"\n").unwrap();
        fs::write(
            src.join("healthy.cpp"),
            "namespace legacy { int f() { return 7; } }\nint main() { return legacy::f() - 7; }\n",
        )
        .unwrap();
        fs::write(
            src.join("user.cpp"),
            // The macro's qualifier is made by `##` (R1, WP-387: refused
            // `pasted`, as a head written whole would be a head site), so no
            // site writes it, and it pins Box.
            "#include \"declarations.h\"\n#define BOX(T) leg##acy::cl::T\nint main() { return BOX(Box)<int>{legacy::cl::sibling()}.value; }\n",
        )
        .unwrap();
        let db = write_cdb(
            &src,
            oracle::oracle().as_command_word(),
            &["definition.cpp", "second.cpp", "healthy.cpp", "user.cpp"],
        );
        InstantiationReaders { root, src, db, store_lock: std::sync::Mutex::new(()) }
    })
}

/// The image of `file` in `overlay` contains `needle`: the explicit
/// instantiation definition, or the `extern template` in `legacy::cl`.
fn assert_image_contains(overlay: &Path, file: &str, needle: &str) {
    let overlay = json::parse(&fs::read(overlay).unwrap()).unwrap();
    let Some(Value::Array(directories)) = get_field(&overlay, "roots") else {
        panic!("missing overlay roots");
    };
    let image = directories
        .iter()
        .filter_map(|dir| match get_field(dir, "contents") {
            Some(Value::Array(files)) => Some(files),
            _ => None,
        })
        .flatten()
        .find(|entry| get_str(entry, "name") == Some(file))
        .unwrap_or_else(|| panic!("{file} is not in the overlay"));
    let image = fs::read_to_string(get_str(image, "external-contents").unwrap()).unwrap();
    assert!(image.contains(needle), "{file}: {image}");
}

const BOX_DEFINITION: &str = "namespace legacy { namespace cl { template class Box<int>; } }";
const BOX_DECLARATION: &str = "} namespace legacy { namespace cl { int before() { return 0; }\n\
     template<class T> struct Box { T value; };\nextern template class Box<int>;\n";

// Design 11 T1, T7 and T8 named their reader failures after the explicit
// instantiation opening guard (ledger row 120). Since Kiln WP-4738 each
// definition has the opening it is written in, so every reader maps in one
// round, both definitions stay where they are written, and the conditional
// reader's use in L1 is edited with the shared header.
#[test]
fn design_11_explicit_instantiation_with_shared_header_and_adl() {
    let root = test_root("design-11-explicit-instantiation");
    let src = design_11_instantiation_files(&root);
    let definition = src.join("definition.cpp");
    let user = src.join("user.cpp");
    let header_only = src.join("header_only.cpp");
    let conditional = src.join("conditional.cpp");
    let two_ways = src.join("read_two_ways.h");
    fs::write(
        &definition,
        "#include \"declarations.h\"\n#include \"adl.h\"\n\
         namespace legacy { namespace cl { template class Box<int>; } }\n\
         int main() { return legacy::cl::Box<int>{legacy::unrelated()}.value + g(make()) - 7; }\n",
    )
    .unwrap();
    fs::write(
        src.join("adl.h"),
        "namespace legacy { struct Arg {}; inline int g(Arg) { return 7; } }\n\
         inline legacy::Arg make() { return {}; }\n",
    )
    .unwrap();
    fs::write(
        &user,
        "#include \"declarations.h\"\n#include \"adl.h\"\n#include \"read_two_ways.h\"\n\
         int use() { return legacy::cl::Box<int>{0}.value + legacy::cl::sibling() + legacy::cl::before() + g(make()) + legacy::only_mover() - 7; }\n",
    )
    .unwrap();
    fs::write(&header_only, "#include \"declarations.h\"\nint g() { return 0; }\n").unwrap();
    fs::write(
        &conditional,
        "#define FROZEN_READER\n#include \"declarations.h\"\n#include \"read_two_ways.h\"\n\
         namespace legacy { namespace cl { template class Box<int>; } }\n\
         int main() { return blind(); }\n",
    )
    .unwrap();
    fs::write(
        &two_ways,
        "namespace legacy { inline int only_mover() { return 0; } }\n\
         #ifdef FROZEN_READER\ninline int blind() { return legacy::only_mover(); }\n#endif\n",
    )
    .unwrap();
    let summary = run_migrate(
        &root,
        &src,
        &["definition.cpp", "user.cpp", "header_only.cpp", "conditional.cpp"],
        Some(DESIGN_11_INSTANTIATION_STAYS),
        None,
    );
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let [round] = rounds_of(&summary) else { panic!("expected one round: {summary:?}") };
    assert_eq!(get_u64(round, "planned"), Some(4));
    assert_eq!(get_u64(round, "unparsed"), Some(0));
    assert_eq!(get_u64(round, "frozen_total"), Some(0));
    assert_eq!(get_u64(round, "h_violation"), Some(0));
    assert_eq!(get_str(round, "edit_set_state"), Some("accepted"));
    assert_eq!(get_field(round, "basis_verified"), Some(&Value::Bool(true)));
    for reader in ["/definition.cpp", "/user.cpp", "/header_only.cpp", "/conditional.cpp"] {
        let observer = unit(&summary, reader);
        assert_eq!(get_str(observer, "round0_status"), Some("ok"), "{reader}");
        assert_eq!(get_field(observer, "frozen"), Some(&Value::Bool(false)), "{reader}");
        assert_eq!(get_field(observer, "edited"), Some(&Value::Bool(true)), "{reader}");
        assert_eq!(get_field(observer, "final_map_failed"), Some(&Value::Bool(false)), "{reader}");
    }
    assert_eq!(
        strs(&summary, "changed_files"),
        [
            src.join("adl.h").to_str().unwrap(),
            src.join("declarations.h").to_str().unwrap(),
            definition.to_str().unwrap(),
            two_ways.to_str().unwrap(),
            user.to_str().unwrap()
        ]
    );
    let vfs = root.join("vfs.json");
    assert_image_contains(&vfs, "definition.cpp", BOX_DEFINITION);
    assert_image_contains(&vfs, "declarations.h", BOX_DECLARATION);
    assert_image_contains(&vfs, "declarations.h", "namespace acme");
    assert_image_contains(&vfs, "read_two_ways.h", "return acme::only_mover();");

    let driver = root.join("user-main.cpp");
    fs::write(&driver, "#include \"src/user.cpp\"\nint main() { return use(); }\n").unwrap();
    for source in [&definition, &driver, &conditional] {
        for overlay in [None, Some(vfs.as_path())] {
            assert_eq!(clang_runs_fixture(source, &root.join("program"), overlay), 0);
        }
    }
}

// Design 11 T2 and T10 named their two failed readers after ledger row 120.
// Since Kiln WP-4738 both readers of the one explicit instantiation definition
// map and are edited alongside the healthy observer. Narrowing `--only` to the
// two readers narrows `--owned` to match, so a seeded narrowed run reuses its
// round-0 surveys on repeat (T10), and T9 repeats the no-edit outcome with the
// healthy observer.
#[test]
#[allow(clippy::too_many_lines)]
fn design_11_explicit_instantiation_readers_map_with_a_healthy_observer() {
    let InstantiationReaders { root, src, db, store_lock } = instantiation_readers();
    // The other reader test uses the same store. Keep the output overlay around
    // until the assertions for this selection finish.
    let _store = store_lock.lock().unwrap();
    let healthy = src.join("healthy.cpp");
    let definition = src.join("definition.cpp");

    let summary = run_migrate_plan(
        root,
        src,
        "--db",
        db.as_os_str(),
        &["definition.cpp", "second.cpp", "healthy.cpp"],
        Some(DESIGN_11_INSTANTIATION_STAYS),
        None,
    );
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let [round] = rounds_of(&summary) else { panic!("expected one map round") };
    assert_eq!(get_u64(round, "planned"), Some(3));
    assert_eq!(get_u64(round, "unparsed"), Some(0));
    assert_eq!(get_u64(round, "frozen_total"), Some(0));
    assert_eq!(get_str(round, "edit_set_state"), Some("accepted"));
    for source in ["/definition.cpp", "/second.cpp", "/healthy.cpp"] {
        let mapped = unit(&summary, source);
        assert_eq!(get_str(mapped, "round0_status"), Some("ok"), "{source}");
        assert_eq!(get_field(mapped, "frozen"), Some(&Value::Bool(false)), "{source}");
        assert_eq!(get_field(mapped, "edited"), Some(&Value::Bool(true)), "{source}");
        assert_eq!(get_field(mapped, "final_map_failed"), Some(&Value::Bool(false)), "{source}");
    }
    assert_eq!(
        strs(&summary, "changed_files"),
        [
            src.join("declarations.h").to_str().unwrap(),
            definition.to_str().unwrap(),
            healthy.to_str().unwrap()
        ]
    );
    let vfs = root.join("vfs.json");
    assert_image_contains(&vfs, "definition.cpp", BOX_DEFINITION);
    assert_image_contains(&vfs, "declarations.h", BOX_DECLARATION);
    for source in ["definition.cpp", "second.cpp", "healthy.cpp"] {
        assert_eq!(
            clang_runs_fixture(&src.join(source), &root.join(format!("{source}.out")), Some(&vfs)),
            0
        );
    }

    let files = ["definition.cpp", "second.cpp"];
    let plan_hex = get_str(&summary, "plan").unwrap();
    let same_plan = std::ffi::OsStr::new(plan_hex);
    let plan_id = Digest::from_hex(plan_hex).unwrap();
    let survey_started = || {
        let store = Store::open(&root.join("store"), Access::Shared).unwrap();
        let bytes = store.latest_run_of_round(&plan_id, Phase::Map, 0).unwrap().unwrap();
        RunRecord::from_bytes(&bytes).unwrap().run.started_unix_ns
    };
    // Narrowing `--only` narrows ownership (excluding `healthy.cpp`), so the
    // first narrowed run refreshes round-0 shards and the repeat reuses them.
    let run_narrow = || {
        run_migrate_plan(
            root,
            src,
            "--plan",
            same_plan,
            &files,
            Some(DESIGN_11_INSTANTIATION_STAYS),
            None,
        )
    };
    let _seed_narrow = run_narrow();
    let narrow_started = survey_started();
    let readers = run_narrow();
    let survey = get_field(get_field(&readers, "phases").unwrap(), "survey").unwrap();
    assert_eq!(get_u64(survey, "peak_rss_max"), Some(0), "both surveys are reused");
    assert_eq!(get_u64(survey, "peak_rss_sum"), Some(0));
    assert_eq!(survey_started(), narrow_started);
    assert_eq!(get_str(&readers, "plan_state"), Some("complete"));
    assert_eq!(get_str(&readers, "stop_reason"), Some("refusal_free"));
    let [round] = rounds_of(&readers) else { panic!("expected one map round") };
    assert_eq!(get_u64(round, "frozen_total"), Some(0));
    assert_eq!(get_str(round, "edit_set_state"), Some("accepted"));
    assert_eq!(
        strs(&readers, "changed_files"),
        [src.join("declarations.h").to_str().unwrap(), definition.to_str().unwrap()]
    );
    assert_image_contains(&vfs, "definition.cpp", BOX_DEFINITION);
    for file in files {
        let observer = unit(&readers, &format!("/{file}"));
        assert_eq!(get_field(observer, "frozen"), Some(&Value::Bool(false)));
        assert_eq!(get_field(observer, "edited"), Some(&Value::Bool(true)));
        assert_eq!(clang_runs_fixture(&src.join(file), &root.join("program"), Some(&vfs)), 0);
    }

    // T9 gives the no-edit outcome with a successfully mapped observer and
    // no frozen readers. Select the healthy observer and keep its only mover.
    let no_edit = run_migrate_plan(
        root,
        src,
        "--plan",
        same_plan,
        &["healthy.cpp"],
        Some("stay legacy::f\n"),
        None,
    );
    assert_eq!(get_str(&no_edit, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_str(&no_edit, "plan_state"), Some("refused"));
    assert_unpublished(&no_edit, "refusal_free");
    let [round] = rounds_of(&no_edit) else { panic!("expected one round") };
    assert_eq!(get_str(round, "edit_set_state"), Some("refused"));
    assert_eq!(get_u64(round, "frozen_total"), Some(0));
    assert_eq!(get_u64(round, "planned"), Some(1));
}

// Design 11 T6. The macro pins Box in round one: `BOX(T) leg##acy::cl::T`
// makes its head's root by a paste, so the name is class X, refused
// `pasted` (WP-387 §4, R1) and pinned by Box. Written `legacy::cl::T`, it
// is a head site since WP-387 and is respelled, pinning nothing
// (`wp387_c2_template_anchor_head_verified`). Until Kiln WP-4738 its
// out-of-line explicit instantiation then failed the round-two map (ledger
// row 120). It now maps in both rounds and stays where it is written.
#[test]
fn wp334_macro_pin_then_explicit_instantiation_maps() {
    let InstantiationReaders { root, src, db, store_lock } = instantiation_readers();
    let _store = store_lock.lock().unwrap();
    let files = ["definition.cpp", "user.cpp"];
    let policy = "stay legacy::cl::before\nstay legacy::cl::after\n";
    let summary = run_migrate_plan(root, src, "--db", db.as_os_str(), &files, Some(policy), None);
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let [first, second] = rounds_of(&summary) else { panic!("expected two rounds") };
    assert_eq!(get_u64(first, "unparsed"), Some(0));
    assert_eq!(get_u64(first, "pins_added"), Some(1));
    assert_eq!(get_str(first, "edit_set_state"), Some("refused"));
    assert_eq!(get_u64(second, "unparsed"), Some(0));
    assert_eq!(get_u64(second, "pins_added"), Some(0));
    assert_eq!(get_u64(second, "frozen_total"), Some(0));
    assert_eq!(get_str(second, "edit_set_state"), Some("accepted"));
    assert_eq!(get_field(second, "basis_verified"), Some(&Value::Bool(true)));
    for file in files {
        let mapped = unit(&summary, &format!("/{file}"));
        assert_eq!(get_str(mapped, "round0_status"), Some("ok"), "{file}");
        assert_eq!(get_field(mapped, "frozen"), Some(&Value::Bool(false)), "{file}");
        assert_eq!(get_field(mapped, "edited"), Some(&Value::Bool(true)), "{file}");
        assert_eq!(get_field(mapped, "final_map_failed"), Some(&Value::Bool(false)), "{file}");
        let Some(Value::Array(evidence)) = get_field(mapped, "round_evidence") else {
            panic!("missing map evidence");
        };
        assert_eq!(evidence.len(), 2, "{file}");
        assert!(evidence.iter().all(|record| get_str(record, "map_failure").is_none()), "{file}");
    }
    let overlay = root.join("vfs.json");
    assert_image_contains(&overlay, "definition.cpp", BOX_DEFINITION);
    assert_image_contains(&overlay, "declarations.h", BOX_DECLARATION);
    for file in files {
        for vfs in [None, Some(overlay.as_path())] {
            assert_eq!(clang_runs_fixture(&src.join(file), &root.join("program"), vfs), 0);
        }
    }
}

#[test]
fn wp4721_qualified_destructor_companion_shares_the_primary_spelling() {
    let root = test_root("wp4721-destructor-companion");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    // WP-4721 identifies the Type companion of the primary destructor row.
    // Only the primary row owns the common qualifier's spelling.
    let destructor = src.join("destructor.cpp");
    fs::write(
        &destructor,
        "namespace legacy::detail { struct Item { ~Item() {} }; }\n\
         namespace legacy { struct Wrapper { detail::Item member; void destroy() { member.detail::Item::~Item(); } }; }\n\
         int main() { legacy::Wrapper w; }\n",
    )
    .unwrap();
    let healthy = src.join("healthy.cpp");
    fs::write(
        &healthy,
        "namespace legacy { int f() { return 7; } }\nint main() { return legacy::f() - 7; }\n",
    )
    .unwrap();
    assert_eq!(clang_runs_fixture(&destructor, &root.join("destructor"), None), 0);

    let summary = run_migrate(&root, &src, &["destructor.cpp", "healthy.cpp"], None, None);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"));
    let [round] = rounds_of(&summary) else { panic!("expected one map round") };
    assert_eq!(get_u64(round, "planned"), Some(2));
    assert_eq!(get_u64(round, "unparsed"), Some(0));
    assert_eq!(get_u64(round, "pins_added"), Some(0));
    assert_eq!(get_str(round, "edit_set_state"), Some("accepted"));

    for (name, file) in [("/destructor.cpp", destructor), ("/healthy.cpp", healthy)] {
        let mapped = unit(&summary, name);
        assert_eq!(get_field(mapped, "final_map_failed"), Some(&Value::Bool(false)));
        assert_eq!(get_field(mapped, "edited"), Some(&Value::Bool(true)));
        assert!(strs(mapped, "final_refusal_reasons").is_empty());
        let binary = root.join(file.file_stem().unwrap()).with_extension("post");
        assert_eq!(clang_runs_fixture(&file, &binary, Some(&root.join("vfs.json"))), 0);
    }
    assert_eq!(strs(&summary, "changed_files").len(), 2);
}

#[test]
fn wp4721_unqualified_destructor_companion_does_not_pin_its_holder() {
    const SOURCE: &str = "namespace legacy {
struct StringRef {};
}
namespace legacy::json {
struct Value {
    void* storage;
    template<class T> T& as() { return *static_cast<T*>(storage); }
    void destroy() { as<StringRef>().~StringRef(); }
};
}
";
    let root = test_root("wp4721-unqualified-destructor");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let file = src.join("value.cpp");
    fs::write(&file, SOURCE).unwrap();
    let clang = oracle::oracle()
        .compile()
        .args(["-std=c++20", "-fsyntax-only"])
        .arg(&file)
        .output()
        .unwrap();
    assert!(clang.status.success(), "{}", String::from_utf8_lossy(&clang.stderr));

    let summary = run_migrate(&root, &src, &["value.cpp"], Some("stay legacy::StringRef\n"), None);
    let [round] = rounds_of(&summary) else { panic!("expected one map round") };
    assert_eq!(get_str(round, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(round, "movers"), Some(1));
    assert_eq!(get_u64(round, "stayers"), Some(1));
    assert_eq!(get_u64(round, "pins_added"), Some(0));
    assert_eq!(site_fields(round), site_fields_of(&[], &[], 0, [0, 0, 0]));
    let mapped = unit(&summary, "/value.cpp");
    assert_eq!(get_field(mapped, "final_map_failed"), Some(&Value::Bool(false)));
    assert_eq!(get_field(mapped, "edited"), Some(&Value::Bool(true)));
    assert_eq!(strs(&summary, "changed_files"), [file.to_str().unwrap()]);
    let clang = oracle::oracle()
        .compile()
        .args(["-std=c++20", "-fsyntax-only", "-ivfsoverlay"])
        .arg(root.join("vfs.json"))
        .arg(&file)
        .output()
        .unwrap();
    assert!(clang.status.success(), "{}", String::from_utf8_lossy(&clang.stderr));
}

fn wp336_destructor_alias_case(name: &str, source: &str, policy: &str, expect_pin: bool) {
    let root = test_root(name);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let file = src.join("value.cpp");
    fs::write(&file, source).unwrap();
    let pre = oracle::oracle()
        .compile()
        .args(["-std=c++20", "-fsyntax-only"])
        .arg(&file)
        .output()
        .unwrap();
    assert!(pre.status.success(), "pre: {}", String::from_utf8_lossy(&pre.stderr));
    let summary = run_migrate(&root, &src, &["value.cpp"], Some(policy), None);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let rounds = rounds_of(&summary);
    assert!(rounds.iter().all(|round| get_u64(round, "unparsed") == Some(0)));
    assert_eq!(
        rounds.iter().any(|round| get_u64(round, "pins_added").unwrap_or(0) > 0),
        expect_pin,
        "{summary:?}"
    );
    let mapped = unit(&summary, "/value.cpp");
    assert_eq!(get_field(mapped, "final_map_failed"), Some(&Value::Bool(false)));
    if expect_pin {
        assert!(
            strs(mapped, "refusal_reasons").iter().any(|reason| reason == "spell_rejected"),
            "{summary:?}"
        );
        // WP-404: the refusal's code, in the round's sites by reason (beside the class's
        // total) and in the pin explanation's `spell` column.
        let first = &rounds[0];
        let sites = get_field(first, "sites_by_reason").unwrap();
        let total = get_u64(sites, "spell_rejected").unwrap();
        assert_eq!(get_u64(sites, "spell_rejected:destructor_conflict"), Some(total), "{sites:?}");
        let pins = fs::read_to_string(root.join("store/pins-explain.1")).unwrap();
        let spell: Vec<&str> = pins
            .lines()
            .filter(|l| l.starts_with("site\tsite_refused\tspell_rejected\t"))
            .map(|l| l.rsplit('\t').next().unwrap())
            .collect();
        assert_eq!(spell, vec!["spell=destructor_conflict"; total as usize], "{pins}");
    }
    // WP-404: the stayer census agrees with the last round.
    let census = get_field(&summary, "stayer_census").unwrap();
    let last = rounds.last().unwrap();
    assert_eq!(get_u64(census, "movers"), get_u64(last, "movers"));
    assert_eq!(get_u64(census, "stayers"), get_u64(last, "stayers"));
    let sum = |field: &str| match get_field(census, field) {
        Some(Value::Object(f)) => f.iter().map(|(_, n)| n.as_u64().unwrap()).sum::<u64>(),
        other => panic!("{field}: {other:?}"),
    };
    assert_eq!(Some(sum("by_rule")), get_u64(census, "stayers"), "{census:?}");
    let s6 = get_field(census, "by_rule").and_then(|r| get_u64(r, "S6:pin")).unwrap_or(0);
    assert_eq!(sum("pinned_by_class"), s6, "{census:?}");
    if expect_pin && s6 > 0 {
        let pinned = get_field(census, "pinned_by_class").unwrap();
        assert!(get_u64(pinned, "spell_rejected:destructor_conflict").is_some(), "{census:?}");
    }
    let vfs = root.join("vfs.json");
    let mut clang = oracle::oracle().compile();
    clang.args(["-std=c++20", "-fsyntax-only"]);
    if vfs.exists() {
        clang.arg("-ivfsoverlay").arg(&vfs);
    }
    let post = clang.arg(&file).output().unwrap();
    assert!(
        post.status.success(),
        "the migrated image must compile: {}",
        String::from_utf8_lossy(&post.stderr)
    );
}

/// The destructor name `~Alias` is a typedef in the moved namespace; only the
/// companion Type row names it. The staying holder must keep finding it.
#[test]
fn wp336_destructor_alias_typedef_moves_away_from_staying_holder() {
    wp336_destructor_alias_case(
        "wp336-dtor-typedef-stay-holder",
        "namespace legacy { struct Impl { ~Impl() {} }; using Alias = Impl; }\n\
         namespace legacy { struct Holder { void destroy(Impl* p) { p->~Alias(); } }; }\n",
        "stay legacy::Holder\n",
        true,
    );
}

/// As above with the typedef staying and the holder moving.
#[test]
fn wp336_destructor_alias_typedef_stays_holder_moves() {
    wp336_destructor_alias_case(
        "wp336-dtor-typedef-stay-alias",
        "namespace legacy { struct Impl { ~Impl() {} }; using Alias = Impl; }\n\
         namespace legacy { void destroy(Impl* p) { p->~Alias(); } }\n",
        "stay legacy::Alias\n",
        true,
    );
}

/// The qualified form: the companion `~Alias` after a shared qualifier.
#[test]
fn wp336_destructor_alias_qualified_typedef_stays_holder_moves() {
    wp336_destructor_alias_case(
        "wp336-dtor-qualified-typedef",
        "namespace legacy { struct Impl { ~Impl() {} }; using Alias = Impl; }\n\
         namespace legacy { void destroy(Impl* p) { p->Impl::~Alias(); } }\n",
        "stay legacy::Alias\n",
        true,
    );
}

#[test]
fn wp336_destructor_alias_preserves_a_template_alias() {
    wp336_destructor_alias_case(
        "wp336-dtor-alias-template",
        "namespace legacy { template<class T> struct Impl { ~Impl() {} }; \
         template<class T> using Alias = Impl<T>; }\n\
         namespace legacy { void destroy(Impl<int>* p) { p->~Alias<int>(); } }\n",
        "stay legacy::Alias\n",
        true,
    );
}

#[test]
fn wp336_destructor_alias_preserves_the_found_using_shadow() {
    wp336_destructor_alias_case(
        "wp336-dtor-using-shadow",
        "namespace external { struct Impl { ~Impl() {} }; typedef Impl Alias; }\n\
         namespace legacy { using external::Alias; }\n\
         namespace legacy { void destroy(external::Impl* p) { p->~Alias(); } }\n",
        "stay legacy::destroy\n",
        true,
    );
}

#[test]
fn wp336_destructor_alias_and_class_share_the_nested_qualifier() {
    const SOURCE: &str = "namespace legacy::detail { struct Impl { ~Impl() {} }; typedef Impl Alias; }\n\
         namespace legacy { void destroy(detail::Impl* p) { p->detail::Impl::~Alias(); } }\n";
    wp336_destructor_alias_case(
        "wp336-dtor-nested-prefix",
        SOURCE,
        "stay legacy::detail::Alias\n",
        true,
    );
    wp336_destructor_alias_case("wp336-dtor-nested-prefix-moves", SOURCE, "", false);
}

#[test]
fn wp336_destructor_alias_in_the_object_class_needs_no_separate_placement() {
    wp336_destructor_alias_case(
        "wp336-dtor-member-alias",
        "namespace legacy { struct Impl { ~Impl() {} using Alias = Impl; }; }\n\
         namespace legacy { void destroy(Impl* p) { p->Impl::~Alias(); } }\n",
        "stay legacy::Impl\n",
        false,
    );
}

#[test]
fn migration_phase_peaks_match_worker_runs() {
    let root = test_root("phase-peaks");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let mut source = String::from(
        "namespace acme { int existing; }\ninline namespace legacy { int local() { return 1; } }\n",
    );
    // Give even a cold worker enough AST work to span the pool's RSS sample interval.
    for i in 0..2_000 {
        writeln!(source, "struct Padding{i} {{ int value; }};").unwrap();
    }
    fs::write(src.join("a.cpp"), source).unwrap();
    let cold = run_migrate(&root, &src, &["a.cpp"], None, None);
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let plan = Digest::from_hex(get_str(&cold, "plan").unwrap()).unwrap();
    let run_of = |round| {
        RunRecord::from_bytes(
            &store.latest_run_of_round(&plan, Phase::Map, round).unwrap().unwrap(),
        )
        .unwrap()
    };
    let run_peaks = |run: &RunRecord| {
        let max = run.jobs.iter().map(|job| job.peak_rss).max().unwrap();
        (max, run.run.peak_rss_sum.max(max))
    };
    let json_peaks = |value: &Value| {
        (get_u64(value, "peak_rss_max").unwrap(), get_u64(value, "peak_rss_sum").unwrap())
    };
    let survey_run = run_of(0);
    let survey = run_peaks(&survey_run);
    assert!(
        survey.0 > 0 && survey_run.run.peak_rss_sum > 0,
        "cold survey workers must be sampled: {:?}",
        survey_run.run
    );
    let phases = get_field(&cold, "phases").unwrap();
    assert_eq!(json_peaks(get_field(phases, "survey").unwrap()), survey);
    let Some(Value::Array(rounds)) = get_field(&cold, "rounds") else { panic!("missing rounds") };
    assert_eq!(rounds.len(), 2, "the inline mismatch pins a mover in round one");
    let mut plan_peaks = (0, 0);
    let mut sampled_plan_rss = 0;
    for round in rounds {
        let run = run_of(get_u64(round, "round").unwrap());
        let expected = run_peaks(&run);
        assert_eq!(json_peaks(round), expected);
        plan_peaks = (plan_peaks.0.max(expected.0), plan_peaks.1.max(expected.1));
        sampled_plan_rss = sampled_plan_rss.max(run.run.peak_rss_sum);
    }
    assert!(plan_peaks.0 > 0 && sampled_plan_rss > 0, "plan workers must be sampled");
    assert_eq!(json_peaks(get_field(phases, "plan").unwrap()), plan_peaks);
    assert_eq!(json_peaks(get_field(phases, "apply").unwrap()), (0, 0));
    let coordinator = get_field(phases, "coordinator").unwrap();
    let coordinator_peak = json_peaks(coordinator);
    assert!(coordinator_peak.0 > 0);
    assert_eq!(coordinator_peak.0, coordinator_peak.1);
    for phase in ["survey", "plan", "apply", "coordinator"] {
        assert!(get_u64(get_field(phases, phase).unwrap(), "wall_ns").unwrap() > 0);
    }
}

/// §6.6, selection. OWN-G2 is an input error; an ordinary fold error
/// produces a summary with one blocked observer and a stable, path-free kind.
#[test]
fn migration_run_distinguishes_unlisted_declarations_from_other_fold_errors() {
    for (case, source, code) in [
        ("unlisted", "#include \"../outside.h\"\n", 2),
        ("destination", "struct acme {}; namespace legacy { int f() { return 1; } }\n", 1),
    ] {
        let root = test_root(case);
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(root.join("outside.h"), "namespace legacy { inline int f() { return 1; } }\n")
            .unwrap();
        fs::write(src.join("a.cpp"), source).unwrap();
        let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["a.cpp"]);
        let summary = root.join("summary.json");
        let (status, stdout, stderr) = run_slip_env(
            &[
                "migrate".into(),
                "run".into(),
                "--db".into(),
                cdb.into(),
                "--from".into(),
                "legacy".into(),
                "--to".into(),
                "acme".into(),
                "--owned".into(),
                src.into(),
                "--store".into(),
                root.join("store").into(),
                "--summary".into(),
                summary.clone().into(),
                "-j".into(),
                "1".into(),
            ],
            Some("1"),
        );
        assert_eq!(status, code, "{case}: {stdout}\n{stderr}");
        if case == "unlisted" {
            assert!(stderr.contains("unlisted_declaring_file"), "{stderr}");
            assert!(!summary.exists());
        } else {
            let report = json::parse(&fs::read(&summary).unwrap()).unwrap();
            assert_eq!(get_str(&report, "stop_reason"), Some("fold_error"));
            assert_eq!(assert_unpublished(&report, "fold_error"), 1);
            assert_eq!(get_str(&report, "plan_state"), Some("refused"));
            let Some(Value::Array(rounds)) = get_field(&report, "rounds") else {
                panic!("missing rounds")
            };
            assert_eq!(get_u64(&rounds[0], "blocked_by_fold"), Some(1));
            assert_eq!(get_str(&rounds[0], "fold_error"), Some("to_not_namespace"));
            // WP-378: the round record keeps the fold's own text beside its kind.
            let detail = get_str(&rounds[0], "fold_error_detail").unwrap();
            assert!(
                detail.starts_with("fold: to_not_namespace: `acme` is a ")
                    && detail
                        .ends_with("not a namespace: no opening of the destination can be written"),
                "{detail}"
            );
            let unit = unit(&report, "/a.cpp");
            assert_eq!(strs(unit, "refusal_reasons"), ["to_not_namespace"]);
        }
        fs::remove_dir_all(root).unwrap();
    }
}

/// R-loop's fixture (WP-295; design 09 §11.3): `h.h`'s inline root is kept (its
/// only member stays by policy) and `a.cpp`'s plain reopening would be renamed.
/// `u()` reaches `m` and `s` through the inline root it does not write: R4
/// `inline_view` until Kiln's KR-5 (ledger row 111). `m()` pins `m`; `s()`
/// reaches the staying `s`, nothing to pin (`pin none`). With `extra` staying `m`
/// too, round 1 offers no pin at all.
fn run_r_loop(
    root: &Path,
    source: (&str, &std::ffi::OsStr),
    name: &str,
    extra_policy: &str,
    max_pins: Option<u64>,
) -> (Value, PathBuf) {
    let (source_flag, source) = source;
    let policy = root.join("policy.txt");
    fs::write(&policy, format!("stay legacy::s()\n{extra_policy}")).unwrap();
    let summary = root.join(format!("{name}.json"));
    let patch = root.join(format!("{name}.patch"));
    let mut args = os(&["migrate", "run", source_flag]);
    args.push(source.into());
    args.extend(os(&["--from", "legacy", "--to", "acme", "--owned"]));
    args.push(root.join("src").into());
    for (flag, path) in [
        ("--policy", policy),
        ("--store", root.join("store")),
        ("--rounds-dir", root.join("rounds")),
        ("--summary", summary.clone()),
        ("--vfs", root.join("vfs.json")),
        ("--patch", patch.clone()),
    ] {
        args.push(flag.into());
        args.push(path.into());
    }
    if let Some(max_pins) = max_pins {
        args.push("--max-pins".into());
        args.push(max_pins.to_string().into());
    }
    args.extend(os(&["-j", "1"]));
    let (code, stdout, stderr) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    (json::parse(&fs::read(summary).unwrap()).unwrap(), patch)
}

struct RLoop {
    _root: case_scratch::Scratch,
    tree: Vec<(PathBuf, Vec<u8>)>,
    continuing: (Value, PathBuf),
    stopping: (Value, PathBuf),
    capped: Value,
    continue_pin_explanations: [String; 2],
}

/// The three R-loop controls read the same sources and round-zero survey.
/// Run them once in order, keeping each summary and the continued run's pin
/// explanations before another command writes to the shared store.
fn r_loop_shared() -> &'static RLoop {
    static RUNS: std::sync::OnceLock<RLoop> = std::sync::OnceLock::new();
    RUNS.get_or_init(|| {
        let root = test_root("rloop");
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(
            src.join("h.h"),
            "#pragma once\ninline namespace legacy {\ninline int s() { return 0; }\n}\n",
        )
        .unwrap();
        fs::write(
            src.join("a.cpp"),
            "#include \"h.h\"\nnamespace legacy {\ninline int m() { return 1; }\n}\n\
             inline int u() { return m() + s(); }\n",
        )
        .unwrap();
        let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["a.cpp"]);
        let tree = ["h.h", "a.cpp", "compile_commands.json"]
            .iter()
            .map(|f| (src.join(f), fs::read(src.join(f)).unwrap()))
            .collect();
        let continuing = run_r_loop(&root, ("--db", cdb.as_os_str()), "continue", "", None);
        let plan = std::ffi::OsStr::new(get_str(&continuing.0, "plan").unwrap());
        let continue_pin_explanations = [1, 2].map(|round| {
            fs::read_to_string(root.join(format!("store/pins-explain.{round}"))).unwrap()
        });
        let stopping = run_r_loop(&root, ("--plan", plan), "stop", "stay legacy::m()\n", None);
        let (capped, _) = run_r_loop(&root, ("--plan", plan), "cap", "", Some(0));
        RLoop { _root: root, tree, continuing, stopping, capped, continue_pin_explanations }
    })
}

/// A round's site and pin-split fields (WP-295, conv-plan-2 §2), each `None` when
/// absent: `sites_by_reason`, `pin_none_by_reason`, `pin_none_files` and
/// `[pins_per_use, pins_hf_only, hf_roots]`.
type SiteFields = (Option<Value>, Option<Value>, Option<u64>, [Option<u64>; 3]);
fn site_fields(round: &Value) -> SiteFields {
    (
        get_field(round, "sites_by_reason").cloned(),
        get_field(round, "pin_none_by_reason").cloned(),
        get_u64(round, "pin_none_files"),
        ["pins_per_use", "pins_hf_only", "hf_roots"].map(|k| get_u64(round, k)),
    )
}
fn site_fields_of(
    sites: &[(&str, i128)],
    pin_none: &[(&str, i128)],
    files: u64,
    split: [u64; 3],
) -> SiteFields {
    let counts = |items: &[(&str, i128)]| {
        Value::Object(items.iter().map(|(k, n)| ((*k).to_owned(), Value::Int(*n))).collect())
    };
    (Some(counts(sites)), Some(counts(pin_none)), Some(files), split.map(Some))
}

fn rounds_of(summary: &Value) -> &[Value] {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { panic!("no rounds") };
    rounds
}

/// R-loop (WP-295): a round whose refusals include a `pin none` site and that
/// still offers a new pin joins it and plans again (the loop stopped at round 1
/// before). Round 2 has no new pin and holds its reader for the final check.
#[test]
fn loop_pin_none_with_new_pins_continues() {
    let fixture = r_loop_shared();
    let (summary, _) = &fixture.continuing;
    let rounds = rounds_of(summary);
    let stops: Vec<&str> = rounds.iter().filter_map(|r| get_str(r, "stop_reason")).collect();
    assert_eq!(stops, ["continue", "continue", "base_verified"], "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "pins_added"), Some(1));
    assert_eq!(get_u64(&rounds[1], "pins_added"), Some(0));
    assert_eq!(get_u64(&rounds[1], "pins_total"), Some(1));
    assert_eq!(get_str(summary, "stop_reason"), Some("base_verified"));
    assert_eq!(get_u64(summary, "pins_added"), Some(1));
    // WP-295 (conv-plan-2 §2): round 1 refuses `m()` (one per-use pin) and `s()`
    // (`pin none`); round 2, with `m` pinned, keeps both sites as its floor. The plain
    // reopening refuses `inline_mismatch` (`inline_unknown` before WP-298).
    assert_eq!(
        site_fields(&rounds[0]),
        site_fields_of(
            &[("inline_mismatch", 1), ("inline_view", 2)],
            &[("inline_view", 1)],
            1,
            [1, 0, 0]
        ),
        "{summary:?}"
    );
    assert_eq!(
        site_fields(&rounds[1]),
        site_fields_of(&[("inline_view", 2)], &[("inline_view", 2)], 1, [0, 0, 0]),
        "{summary:?}"
    );
    // The pin dump has a line per refused site: cause, reason, file, pins.
    for (round, want) in [
        (
            1,
            vec![
                "site_refused inline_mismatch a.cpp pins=1",
                "site_refused inline_view a.cpp pins=0",
                "site_refused inline_view a.cpp pins=1",
            ],
        ),
        (2, vec!["site_refused inline_view a.cpp pins=0", "site_refused inline_view a.cpp pins=0"]),
    ] {
        let text = &fixture.continue_pin_explanations[round - 1];
        let mut sites: Vec<String> = text
            .lines()
            .filter(|l| l.starts_with("site\t"))
            .map(|l| {
                let c: Vec<&str> = l.split('\t').collect();
                assert_eq!(c.len(), 12, "{l}");
                let file = c[3].rsplit('/').next().unwrap();
                format!("{} {} {file} {}", c[1], c[2], c[7])
            })
            .collect();
        sites.sort();
        assert_eq!(sites, want, "round {round}: {text}");
    }
}

/// The reader is bounded even when the first round has no pin.
#[test]
fn loop_pin_none_without_new_pins_withholds_the_reader() {
    let (summary, _) = &r_loop_shared().stopping;
    let rounds = rounds_of(summary);
    assert_eq!(rounds.len(), 2, "{summary:?}");
    assert_eq!(get_str(&rounds[0], "stop_reason"), Some("continue"));
    assert_eq!(get_u64(&rounds[0], "pins_added"), Some(0));
    assert_eq!(get_u64(&rounds[0], "frozen_added"), Some(1));
    assert_eq!(get_str(summary, "stop_reason"), Some("base_verified"));
    assert_eq!(get_str(summary, "plan_state"), Some("partial"));
}

/// A blocking refusal is never applied. Verify reads the original tree as
/// a fresh candidate after the sole reader was withheld.
#[test]
fn loop_never_applies_refused_set() {
    let fixture = r_loop_shared();
    for (tag, (summary, patch)) in [("continue", &fixture.continuing), ("stop", &fixture.stopping)]
    {
        assert_eq!(get_str(summary, "stop_reason"), Some("base_verified"), "{tag}");
        assert!(get_str(summary, "overlay").is_some(), "{tag}");
        let gate = get_field(rounds_of(summary).last().unwrap(), "publication").unwrap();
        assert_eq!(get_field(gate, "checked"), Some(&Value::Bool(true)));
        assert_eq!(get_field(gate, "rejected"), Some(&Value::Array(vec![])));
        assert_eq!(get_field(summary, "changed_files"), Some(&Value::Array(vec![])), "{tag}");
        assert_eq!(fs::read(patch).unwrap(), b"", "{tag}");
        for (path, bytes) in &fixture.tree {
            assert_eq!(
                content_digest(&fs::read(path).unwrap()),
                content_digest(bytes),
                "{tag}: {}",
                path.display()
            );
        }
        let last = rounds_of(summary).last().unwrap();
        assert_eq!(get_str(last, "edit_set_state"), Some("refused"), "{tag}");
    }
}

/// History fields (WP-295, D-C): every round records the movers and stayers its
/// basis gives and the stay set by first rule; the summary records the pins added
/// and the budget (2% of round 1's movers, rounded up). `--max-pins` stops the run
/// with `max_pins` before the pins in force pass it.
#[test]
fn migrate_run_records_movers_and_enforces_max_pins() {
    let fixture = r_loop_shared();
    let (summary, _) = &fixture.continuing;
    let rounds = rounds_of(summary);
    // Round 1: `m` and `u`'s block... `s` stays by policy (S3), `m` moves.
    assert_eq!(get_u64(&rounds[0], "movers"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "stayers"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&rounds[1], "movers"), Some(0), "{summary:?}");
    assert_eq!(get_u64(&rounds[1], "stayers"), Some(2), "{summary:?}");
    let Some(Value::Object(seeds)) = get_field(&rounds[1], "stay_seeds_by_rule") else {
        panic!("no seeds: {summary:?}")
    };
    let total: u64 =
        seeds.iter().map(|(_, n)| if let Value::Int(n) = n { *n as u64 } else { 0 }).sum();
    assert_eq!(total, get_u64(&rounds[1], "stay_set_size").unwrap(), "{summary:?}");
    assert_eq!(get_u64(summary, "pin_budget"), Some(1));
    assert_eq!(get_field(summary, "pins_over_budget"), Some(&Value::Bool(false)));

    // The same run with `--max-pins 0`: round 1's new pin passes it.
    let summary = &fixture.capped;
    assert_eq!(get_str(summary, "stop_reason"), Some("max_pins"), "{summary:?}");
    assert_eq!(get_u64(summary, "rounds_run"), Some(1));
    assert_eq!(get_field(summary, "overlay"), Some(&Value::Null));
}

/// WP-407 + S2 linkage-identity guard: in round 1 `dead(P)` stays via S2
/// without S4 holding `P`, so `stay-explain.1` records `adl_reach_lost`. Then
/// the plan-time S2 linkage-identity guard pins `P` so linking against the
/// unseen provider of `dead` stays intact, leaving `summary.json`'s final
/// `adl_reach_lost` at 0.
fn assert_dead_reach_lost(root: &Path, text: &str) {
    let lost: Vec<Vec<&str>> = text
        .lines()
        .filter(|l| l.starts_with("adl_reach_lost\t"))
        .map(|l| l.split('\t').collect())
        .collect();
    assert_eq!(lost.len(), 1, "{text}");
    assert_eq!(lost[0].len(), 5, "{text}");
    assert_eq!(lost[0][1], "legacy::dead(legacy::P)", "{text}");
    assert!(lost[0][3].starts_with("from=legacy::P="), "{text}");
    assert!(lost[0][4].starts_with("at=") && lost[0][4].contains("h.h@"), "{text}");
    let pins = fs::read_to_string(root.join("store").join("pins-explain.1")).unwrap();
    assert!(
        pins.lines().any(|l| l.contains("\tlinkage_identity\t") && l.contains("legacy::P")),
        "expected round-1 linkage_identity pin for legacy::P:\n{pins}"
    );
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_u64(&summary, "adl_reach_lost"), Some(0));
}

/// The stay explanation (WP-295, `spec/harness.md` §6.6): each round writes
/// `stay-explain.<round>` to the store, a line per stay-set entry with its first rule,
/// the arm that fired and what it came through: a namespace-scope function declared
/// only (S2 `declared_only`), a class held by a used declared-only member (S2
/// `member[…]`), the primary template of a declared-only explicit specialization (S7,
/// `dependent_to_primary`) and the policy (S3). A declared-only free function over a
/// class (`dead(P)`) stays without holding the class: its lost reach has an
/// `adl_reach_lost` line and the summary counts it (WP-407).
#[test]
fn migrate_run_writes_stay_explanation() {
    let root = test_root("stay-explain");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let h = "#pragma once\nnamespace legacy {\n\
             struct C { int f(); int g() { return 1; } };\n\
             int only();\n\
             template <class T> int t(T) { return 0; }\n\
             template <> int t<char>(char);\n\
             inline int s() { return 0; }\n\
             struct P {};\n\
             int dead(P);\n}\n";
    let a = "#include \"h.h\"\nnamespace legacy {\ninline int m() { return 1; }\n}\n\
             int u() { legacy::C c; return c.f() + legacy::only() + legacy::m() + legacy::s()\n\
                 + legacy::dead({}) + legacy::t<char>('x'); }\n";
    fs::write(src.join("h.h"), h).unwrap();
    fs::write(src.join("a.cpp"), a).unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["a.cpp"]);
    let policy = root.join("policy.txt");
    fs::write(&policy, "stay legacy::s()\n").unwrap();
    let mut args: Vec<OsString> = os(&["migrate", "run", "--db"]);
    args.push(cdb.into());
    args.extend(os(&["--from", "legacy", "--to", "acme", "--owned"]));
    args.push(src.into());
    for (flag, path) in [
        ("--policy", policy),
        ("--store", root.join("store")),
        ("--summary", root.join("summary.json")),
    ] {
        args.push(flag.into());
        args.push(path.into());
    }
    args.extend(os(&["-j", "1"]));
    let (code, stdout, stderr) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    let text = fs::read_to_string(root.join("store").join("stay-explain.1")).unwrap();
    assert_dead_reach_lost(&root, &text);
    // Each line without its key column and with the `at` file reduced to its name.
    let lines: Vec<String> = text
        .lines()
        .filter(|l| !l.starts_with("adl_reach_lost\t"))
        .map(|l| {
            let mut cols: Vec<&str> = l.split('\t').collect();
            assert_eq!(cols.len(), 6, "{l}");
            cols.remove(3);
            let (prefix, rest) = cols[4]
                .strip_prefix("decl=")
                .map_or(("at", cols[4].trim_start_matches("at=")), |r| ("decl", r));
            let loc = rest.rsplit('/').next().unwrap_or("");
            let via = cols[3].split(':').next().unwrap();
            format!("{} {} {} {via} {prefix}={loc}", cols[0], cols[1], cols[2])
        })
        .collect();
    assert_eq!(
        lines,
        [
            "S2 declared_only legacy::dead(legacy::P) via=0 decl=h.h",
            "S2 declared_only legacy::only() via=0 decl=h.h",
            "S2 declared_only legacy::t<char>(char) via=0 decl=h.h",
            "S2 member[virtual=0,used=1,incomplete=0] legacy::C via=1 decl=h.h",
            "S3 policy legacy::s() via=0 at=",
            "S7 dependent_to_primary legacy::t via=1 at=",
        ],
        "{text}"
    );
    // WP-404 (F5): the census counts per rule and arm, without the arm's per-unit
    // detail: `legacy::C`'s `member[…]` is `S2:member`.
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let Some(Value::Object(by_rule)) =
        get_field(&summary, "stayer_census").and_then(|c| get_field(c, "by_rule"))
    else {
        panic!("{summary:?}")
    };
    assert!(by_rule.iter().all(|(k, _)| !k.contains('[')), "{by_rule:?}");
    assert!(by_rule.iter().any(|(k, _)| k == "S2:member"), "{by_rule:?}");
    // The S7 line names the specialization it came from.
    let t = text.lines().find(|l| l.starts_with("S7\t")).unwrap();
    assert!(t.contains("\tvia=1:legacy::t<char>(char)="), "{t}");
    // Sorted by (rule, arm, name, key), so the bytes do not depend on fold order (a
    // second run was the check; this keeps the binary's CPU within budget).
    let sort_key = |l: &&str| {
        let c: Vec<&str> = l.split('\t').collect();
        (c[0].to_owned(), c[1].to_owned(), c[2].to_owned(), c[3].to_owned())
    };
    let entries: Vec<&str> = text
        .lines()
        .filter(|l| !l.starts_with("incomplete_use\t") && !l.starts_with("adl_reach_lost\t"))
        .collect();
    assert!(entries.windows(2).all(|w| sort_key(&w[0]) < sort_key(&w[1])), "{text}");
    // The round's pins by refusal class sit next to it, well formed and as deterministic.
    assert_pins_explain_well_formed(&root.join("store").join("pins-explain.1"));
}

/// The lines of a `pins-explain.<round>` (`spec/harness.md` §6.6): class lines, then
/// site lines (WP-295, conv-plan-2 §2), then pin lines, then adopted lines; all but
/// the site lines sorted. Each pin line's key has an adopted line.
fn assert_pins_explain_well_formed(path: &Path) {
    let pins = fs::read_to_string(path).unwrap();
    let kind = |l: &str| {
        let cols: Vec<&str> = l.split('\t').collect();
        match cols[0] {
            "class" => assert!(cols.len() == 6 && cols[2].starts_with("sites="), "{l}"),
            "site" => assert!(cols.len() == 12 && cols[7].starts_with("pins="), "{l}"),
            "pin" => assert!(cols.len() == 4 && cols[3].starts_with("classes="), "{l}"),
            "adopted" => assert!(cols.len() == 8 && cols[3].starts_with("source="), "{l}"),
            _ => panic!("{l}"),
        }
        ["class", "site", "pin", "adopted"].iter().position(|k| *k == cols[0]).unwrap()
    };
    let lines: Vec<(usize, &str)> = pins.lines().map(|l| (kind(l), l)).collect();
    assert!(lines.windows(2).all(|w| w[0].0 <= w[1].0), "{pins}");
    assert!(lines.windows(2).all(|w| w[0].0 != w[1].0 || w[0].0 == 1 || w[0].1 < w[1].1), "{pins}");
    let pinned: Vec<&str> = pins
        .lines()
        .filter(|l| l.starts_with("pin\t"))
        .map(|l| l.split('\t').nth(1).unwrap())
        .collect();
    let mut adopted: Vec<&str> = pins
        .lines()
        .filter(|l| l.starts_with("adopted\t"))
        .map(|l| l.split('\t').nth(1).unwrap())
        .collect();
    adopted.dedup();
    assert_eq!(adopted, pinned, "{pins}");
}

/// WP-407: a defined free function held by policy (`stay legacy::dead(legacy::P)`)
/// stays without holding `P` (and without triggering S2 linkage-identity pinning),
/// so `summary.json` reports `adl_reach_lost == 1`.
#[test]
fn migrate_run_summary_counts_defined_stayer_adl_reach_lost() {
    let root = test_root("stay-explain-defined-adl-lost");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let h = "#pragma once\nnamespace legacy {\n\
             struct P {};\n\
             inline int dead(P) { return 0; }\n}\n";
    let a = "#include \"h.h\"\nint u() { return legacy::dead({}); }\n";
    fs::write(src.join("h.h"), h).unwrap();
    fs::write(src.join("a.cpp"), a).unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["a.cpp"]);
    let policy = root.join("policy.txt");
    fs::write(&policy, "stay legacy::dead(legacy::P)\n").unwrap();
    let mut args: Vec<OsString> = os(&["migrate", "run", "--db"]);
    args.push(cdb.into());
    args.extend(os(&["--from", "legacy", "--to", "acme", "--owned"]));
    args.push(src.into());
    for (flag, path) in [
        ("--policy", policy),
        ("--store", root.join("store")),
        ("--summary", root.join("summary.json")),
    ] {
        args.push(flag.into());
        args.push(path.into());
    }
    args.extend(os(&["-j", "1"]));
    let (code, stdout, stderr) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_u64(&summary, "adl_reach_lost"), Some(1), "{summary:?}");
}

/// WP-329 MF-4, `spec/migrate.md` §11.7. The round that cures a refused
/// opening cannot yet certify the wrapped projection. Its pair's other
/// movers must remain eligible for the next round's exact-site query.
#[test]
fn wp329_refused_opening_does_not_pin_other_paired_movers() {
    const LOOKUP: &str = "#pragma once\nnamespace legacy {\nint outside() { return 0; }\n\
        namespace sys {\nint moving() { return 0; }\nvoid run();\n\
        int moving2() { return 0; }\n}\n}\n";
    const PLAIN: &str = "namespace legacy {\nint formatv() { return 0; }\n}\n";
    const MACRO: &str = "#define LEGACY_DEFINITION namespace legacy { int formatv() { return 0; } }\nLEGACY_DEFINITION\n";
    const NESTED: &str = "namespace legacy {\nnamespace [[deprecated]] detail {\n\
        int held() { return 0; }\n\
        int formatv() { return 0; }\n}\n}\n";
    for (tag, here, other, reason) in [
        ("plain", "", PLAIN, None),
        ("separate", "", MACRO, Some("macro_body")),
        ("same", MACRO, "", Some("macro_body")),
        ("nested", "", NESTED, Some("stay_not_honoured")),
    ] {
        let nested = tag == "nested";
        let root = test_root(tag);
        let main = root.join("main.cpp");
        let policy = root.join("policy");
        let store = root.join("store");
        let summary = root.join("summary.json");
        let vfs = root.join("vfs.json");
        fs::write(root.join("lookup.h"), format!("{LOOKUP}{here}")).unwrap();
        fs::write(root.join("other.h"), other).unwrap();
        let call = if nested { "detail::formatv() + detail::held()" } else { "formatv()" };
        let source = format!(
            "#include \"lookup.h\"\n#include \"other.h\"\nusing namespace legacy;\n\
             void sys::run() {{}}\nint main() {{ sys::run();\n\
             return outside() + sys::moving() + sys::moving2() + {call}; }}\n"
        );
        fs::write(&main, source).unwrap();
        let extra_policy = if nested { "stay legacy::detail::held\n" } else { "" };
        fs::write(&policy, format!("stay legacy::sys::run\n{extra_policy}")).unwrap();
        let cdb = write_cdb(&root, oracle::oracle().as_command_word(), &["main.cpp"]);
        let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
        for (flag, path) in [
            ("--db", cdb.as_path()),
            ("--owned", root.as_ref()),
            ("--policy", &policy),
            ("--store", &store),
            ("--summary", &summary),
            ("--vfs", &vfs),
        ] {
            args.extend([flag.into(), path.into()]);
        }
        let (code, out, err) = run_slip_env(&args, Some("1"));
        assert_eq!(code, 0, "{tag}: {out}\n{err}");
        let summary = json::parse(&fs::read(summary).unwrap()).unwrap();
        let rounds = rounds_of(&summary);
        let refused = reason.is_some();
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
        assert_eq!(rounds.len(), if refused { 2 } else { 1 }, "{tag}: {summary:?}");
        assert_eq!(
            get_u64(&rounds[0], "pins_added"),
            Some(u64::from(refused)),
            "{tag}: {summary:?}"
        );
        // WP-382 (M-0): the pin of a refused macro opening is macro-held (in round 1
        // and in the run's line); H-F's pin at a plain opening is not.
        let held = u64::from(reason == Some("macro_body"));
        assert_eq!(get_u64(&rounds[0], "macro_held"), Some(held), "{tag}: {summary:?}");
        assert_eq!(get_u64(&summary, "macro_held"), Some(held), "{tag}: {summary:?}");
        assert_eq!(get_u64(&rounds[0], "macro_pin_none"), Some(0), "{tag}: {summary:?}");
        if let Some(reason) = reason {
            let sites = get_field(&rounds[0], "sites_by_reason").unwrap();
            assert_eq!(get_u64(sites, reason), Some(1), "{tag}: {summary:?}");
            assert_eq!(get_u64(sites, "declarator_placement_unknown"), None, "{tag}: {summary:?}");
            assert_eq!(get_u64(&rounds[0], "pin_none_files"), Some(0), "{tag}: {summary:?}");
        }
        let stays =
            fs::read_to_string(store.join(format!("stay-explain.{}", rounds.len()))).unwrap();
        let stays = stays
            .lines()
            .map(|line| line.split('\t').take(3).collect::<Vec<_>>())
            .collect::<Vec<_>>();
        let mut want = vec![vec!["S3", "policy", "legacy::sys::run()"]];
        if nested {
            want.insert(0, vec!["S3", "policy", "legacy::detail::held()"]);
        }
        if refused {
            let name = if nested { "legacy::detail::formatv()" } else { "legacy::formatv()" };
            want.push(vec!["S6", "pin", name]);
        }
        assert_eq!(stays, want, "{tag}: {summary:?}");
        assert_eq!(clang_runs_fixture(&main, &root.join("pre"), None), 0, "{tag}");
        assert_eq!(clang_runs_fixture(&main, &root.join("post"), Some(&vfs)), 0, "{tag}");
    }
}

/// The split overload's own cure must not take unrelated directive movers.
#[test]
fn wp329_overload_split_pins_only_the_curing_overloads() {
    const G: &str = "int sys::g(double) { return 2; }\n";
    const H: &str = "int sys::h(int) { return 3; }\nint sys::h(double) { return 4; }\n";
    for (tag, separate, two) in
        [("same-file", false, false), ("other-header", true, false), ("independent", false, true)]
    {
        let root = test_root(tag);
        let src = root.join("src");
        fs::create_dir(&src).unwrap();
        let h_decls = if two { "int h(int);\nint h(double);\n" } else { "" };
        fs::write(
            src.join("lookup.h"),
            format!(
                "#pragma once\nnamespace legacy {{\nnamespace sys {{\nint moving() {{ return 0; }}\nint g(int);\nint g(double);\n{h_decls}int moving2() {{ return 0; }}\n}}\n}}\n"
            ),
        )
        .unwrap();
        fs::write(
            src.join("other.h"),
            "#pragma once\nnamespace legacy {\nint formatv() { return 0; }\n}\n",
        )
        .unwrap();
        let g_def = if separate {
            fs::write(src.join("cure.h"), G).unwrap();
            "#include \"cure.h\"\n"
        } else {
            G
        };
        let (h_def, h_calls, policy) = if two {
            (
                H,
                " + sys::h(1) + sys::h(1.0) - 7",
                "stay legacy::sys::g(int)\nstay legacy::sys::h(int)\n",
            )
        } else {
            ("", "", "stay legacy::sys::g(int)\n")
        };
        let main = src.join("main.cpp");
        fs::write(
            &main,
            format!(
                "#include \"lookup.h\"\n#include \"other.h\"\nusing namespace legacy;\nint sys::g(int) {{ return 1; }}\n{g_def}{h_def}int main() {{ return sys::g(1) + sys::g(1.0) - 3 + sys::moving() + sys::moving2() + formatv(){h_calls}; }}\n"
            ),
        )
        .unwrap();
        let summary = run_migrate(&root, &src, &["main.cpp"], Some(policy), None);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
        let rounds = rounds_of(&summary);
        // Split-session certification moves the moving overload(s) directly
        // without pinning them or unrelated directive movers (`formatv`).
        assert_eq!(rounds.len(), 1, "{tag}: {summary:?}");
        assert_eq!(get_u64(&rounds[0], "pins_added"), Some(0), "{tag}: {summary:?}");
        assert_eq!(get_u64(&rounds[0], "pin_none_files"), Some(0), "{tag}: {summary:?}");
        assert!(
            get_u64(&rounds[0], "movers").is_some_and(|movers| movers >= if two { 5 } else { 4 }),
            "{tag}: {summary:?}"
        );
        assert_eq!(clang_runs_fixture(&main, &root.join("pre"), None), 0, "{tag}");
        assert_eq!(
            clang_runs_fixture(&main, &root.join("post"), Some(&root.join("vfs.json"))),
            0,
            "{tag}"
        );
    }
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

/// P13 (review of WP-295, WA-0; owned by WP-311): `V`'s out-of-line member `get` is
/// defined in the read-only `dep/impl.h`, and the fold moves `V` anyway. The
/// post-image does not compile (`dep/impl.h:2:43: error: no template named 'V'`).
/// Before WP-250 the run published it and Clang and `slip verify` caught it.
/// WP-250's publication gate verifies the image first: the unit is `not_parsed`
/// at a point no edit wrote, so it is frozen. WP-474 checks the resulting
/// base and publishes its empty overlay. Neither file of the reader nor
/// the read-only definition may acquire a replacement.
#[test]
fn p13_mover_defined_in_read_only_file_is_caught_by_the_publication_gate() {
    let root = test_root("p13");
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    fs::write(
        src.join("h.h"),
        "#pragma once\nnamespace legacy { template <class T> struct V { int get(); \
         int k() { return 2; } }; }\n#include \"dep/impl.h\"\n",
    )
    .unwrap();
    fs::write(
        dep.join("impl.h"),
        "#pragma once\nnamespace legacy { template <class T> int V<T>::get() { return 1; } }\n",
    )
    .unwrap();
    let u = src.join("u.cpp");
    fs::write(&u, "#include \"h.h\"\nint f() { legacy::V<int> v; return v.get() + v.k(); }\n")
        .unwrap();
    let files = [src.join("h.h"), dep.join("impl.h"), u.clone()];
    let before = files.each_ref().map(|p| fs::read(p).unwrap());
    let clangxx = oracle::oracle();
    let cdb = write_cdb(&src, clangxx.as_command_word(), &["u.cpp"]);
    let migrate_store = root.join("migrate-store");
    let summary_path = root.join("summary.json");
    let vfs_path = root.join("vfs.json");
    let decl_path = root.join("declared.decl");
    let mut args: Vec<OsString> = os(&["migrate", "run", "--db"]);
    args.push(cdb.clone().into());
    args.extend(os(&["--from", "legacy", "--to", "acme", "--owned"]));
    args.push(src.clone().into());
    for (flag, path) in [
        ("--readonly", dep.clone()),
        ("--store", migrate_store.clone()),
        ("--summary", summary_path.clone()),
        ("--vfs", vfs_path.clone()),
        ("--declared", decl_path.clone()),
    ] {
        args.push(flag.into());
        args.push(path.into());
    }
    args.extend(os(&["-j", "1"]));
    let (code, stdout, stderr) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    let summary = json::parse(&fs::read(&summary_path).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{summary:?}");
    assert_eq!(files.each_ref().map(|p| fs::read(p).unwrap()), before);
    let id = Digest::from_hex(get_str(&summary, "overlay").unwrap()).unwrap();
    let store = Store::open(&migrate_store, Access::Shared).unwrap();
    let bytes = store.read_object(Object::Overlay, &id).unwrap().unwrap();
    let overlay = Overlay::from_bytes(&bytes).unwrap();
    let [only] = overlay.files.as_slice() else { panic!("{overlay:?}") };
    assert_eq!(only.path, u.as_os_str().as_bytes());
    assert_eq!(only.pre, only.post);
    assert_eq!(only.pre.content, content_digest(&before[2]));
    assert!(only.spans.is_empty());
    let vfs = json::parse(&fs::read(&vfs_path).unwrap()).unwrap();
    assert_eq!(get_field(&vfs, "roots"), Some(&Value::Array(vec![])));
    let u_unit = unit(&summary, "/u.cpp");
    assert_eq!(get_field(u_unit, "edited"), Some(&Value::Bool(false)), "{summary:?}");
    assert_eq!(get_field(u_unit, "frozen"), Some(&Value::Bool(true)), "{summary:?}");
    let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else { panic!("{summary:?}") };
    let gate = get_field(&rounds[0], "publication").expect("round 1's stop was gated");
    let Some(Value::Array(rejected)) = get_field(gate, "rejected") else { panic!("{gate:?}") };
    let observer = get_str(u_unit, "observer").unwrap();
    assert_eq!(rejected.len(), 1, "{gate:?}");
    assert_eq!(get_str(&rejected[0], "observer"), Some(observer), "{gate:?}");
    assert_eq!(get_u64(gate, "frozen_added"), Some(1), "{gate:?}");
    assert_eq!(rounds.len(), 2);
    let final_gate = get_field(&rounds[1], "publication").unwrap();
    assert_eq!(get_field(final_gate, "checked"), Some(&Value::Bool(true)));
    assert_eq!(get_field(final_gate, "rejected"), Some(&Value::Array(vec![])));
    assert_eq!(get_u64(final_gate, "unverified"), Some(0));
}

#[path = "migrate_run/wp329_retained_spelling.rs"]
mod wp329_retained_spelling;

#[path = "migrate_run/wp218_split_lookup.rs"]
mod wp218_split_lookup;
#[path = "migrate_run/wp438_judge.rs"]
mod wp438_judge;
#[path = "migrate_run/wp463_ladders.rs"]
mod wp463_ladders;
#[path = "migrate_run/wp465_reselected.rs"]
mod wp465_reselected;
#[path = "migrate_run/wp468_body.rs"]
mod wp468_body;
#[path = "migrate_run/wp471_convergence.rs"]
mod wp471_convergence;
#[path = "migrate_run/wp471_repair.rs"]
mod wp471_repair;
#[path = "migrate_run/wp496_ladder.rs"]
mod wp496_ladder;
#[path = "migrate_run/wp512_created.rs"]
mod wp512_created;

#[path = "migrate_run/reread_definitions.rs"]
mod reread_definitions;
#[path = "migrate_run/wp495_census.rs"]
mod wp495_census;
#[path = "migrate_run/wp500_directives.rs"]
mod wp500_directives;
#[path = "migrate_run/wp500_opening.rs"]
mod wp500_opening;
#[path = "migrate_run/wp501_block_scope.rs"]
mod wp501_block_scope;
#[path = "migrate_run/wp501_census.rs"]
mod wp501_census;
#[path = "migrate_run/wp501_friends.rs"]
mod wp501_friends;
#[path = "migrate_run/wp506_recheck.rs"]
mod wp506_recheck;
#[path = "migrate_run/wp509.rs"]
mod wp509;
#[path = "migrate_run/wp511_alias.rs"]
mod wp511_alias;
#[path = "migrate_run/wp511_overloads.rs"]
mod wp511_overloads;
#[path = "migrate_run/wp513.rs"]
mod wp513;
#[path = "migrate_run/wp549.rs"]
mod wp549;
#[path = "migrate_run/wp571_judge.rs"]
mod wp571_judge;
#[path = "migrate_run/wp571_split.rs"]
mod wp571_split;
#[path = "migrate_run/wp584_comparisons.rs"]
mod wp584_comparisons;
#[path = "migrate_run/wp584_compilers.rs"]
mod wp584_compilers;
#[path = "migrate_run/wp584_control.rs"]
mod wp584_control;
#[path = "migrate_run/wp584_engine.rs"]
mod wp584_engine;
#[path = "migrate_run/wp584_operators.rs"]
mod wp584_operators;
#[path = "migrate_run/wp584_programs.rs"]
mod wp584_programs;
#[path = "migrate_run/wp584_readers.rs"]
mod wp584_readers;
#[path = "migrate_run/wp603_proposals.rs"]
mod wp603_proposals;

#[path = "migrate_run/skipped_includes.rs"]
mod skipped_includes;
#[path = "migrate_run/wp438_diagnostics.rs"]
mod wp438_diagnostics;
#[path = "migrate_run/wp477_ownership.rs"]
mod wp477_ownership;

#[path = "migrate_run/wp259_image_lookup.rs"]
mod wp259_image_lookup;
#[path = "migrate_run/wp263_unpaired_directive.rs"]
mod wp263_unpaired_directive;

/// WP-343: one fixture of `spec/landed/migrate/WP-343.md` run end to end:
/// `migrate run` (read-only `src/dep/`, the rest owned), the post-image of each
/// TU compiled by real `clang++` through the overlay, and `slip verify` on every
/// edited observer. Returns the patch and the verify report.
fn wp343_run(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (String, Value) {
    let (patch, report, _) = wp343_run_summary(tag, files, tus);
    (patch, report)
}

/// [`wp343_run`], also returning the run's summary.
fn wp343_run_summary(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (String, Value, Value) {
    wp343_run_edited(tag, files, tus, true)
}

/// Copies the migrate run's overlay and its post-image blobs into the verify store.
fn wp343_publish_overlay(migrate_store: &Path, verify_store: &Path, ov_id: &Digest) {
    let mstore = Store::open(migrate_store, Access::Shared).unwrap();
    let ov_bytes = mstore.read_object(Object::Overlay, ov_id).unwrap().unwrap();
    let ov = Overlay::from_bytes(&ov_bytes).unwrap();
    let vstore = Store::open(verify_store, Access::Exclusive).unwrap();
    for f in &ov.files {
        vstore.publish_blob(&mstore.read_blob(&f.post.content).unwrap().unwrap()).unwrap();
    }
    vstore.publish_object(Object::Overlay, &ov_bytes).unwrap();
}

/// As [`wp343_run_summary`], except that when `every_edited` is false a unit may
/// be left unedited (the report then covers the edited ones, and is `Null` when
/// there is none).
fn wp343_run_edited(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    every_edited: bool,
) -> (String, Value, Value) {
    wp343_run_rebuilt(tag, files, tus, every_edited, None)
}

/// Clang accepts each of `tus` on the image `vfs` overlays on `src`.
fn wp343_compile_image(tag: &str, src: &Path, vfs: &Path, tus: &[&str], patch_text: &str) {
    wp343_compile_image_standard(tag, "c++20", src, vfs, tus, patch_text);
}

fn wp343_compile_image_standard(
    tag: &str,
    standard: &str,
    src: &Path,
    vfs: &Path,
    tus: &[&str],
    patch_text: &str,
) {
    for tu in tus {
        let output = oracle::oracle()
            .compile()
            .args([&format!("-std={standard}"), "-fsyntax-only"])
            .arg(format!("-I{}", src.display()))
            .arg("-ivfsoverlay")
            .arg(vfs)
            .arg(src.join(tu))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{tag}: {tu} post-image: {}\n{patch_text}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// [`wp343_run_edited`], with `rebuilt` (a subdirectory of the sources) passed to
/// `migrate run` as `--rebuilt` (WP-379): the build writes its files, so no edit
/// may touch them.
fn wp343_run_rebuilt(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    every_edited: bool,
    rebuilt: Option<&str>,
) -> (String, Value, Value) {
    wp343_run_image(tag, files, tus, every_edited, rebuilt, &[], &|_, _| ())
}

/// [`wp343_run_rebuilt`] with further `migrate run` options, and `on_image`
/// called with the sources and the overlay of the compiled post image.
fn wp343_run_image(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    every_edited: bool,
    rebuilt: Option<&str>,
    options: &[&str],
    on_image: &dyn Fn(&Path, &Path),
) -> (String, Value, Value) {
    let root = test_root(&format!("wp343-{tag}"));
    wp343_run_in(&root, tag, files, tus, every_edited, rebuilt, options, "c++20", on_image)
}

/// Keep the migrate store available to tests that inspect the map decisions.
fn wp343_run_at(
    root: &Path,
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    every_edited: bool,
    rebuilt: Option<&str>,
) -> (String, Value, Value) {
    wp343_run_in(root, tag, files, tus, every_edited, rebuilt, &[], "c++20", &|_, _| ())
}

/// The body of [`wp343_run_image`] and [`wp343_run_at`]: the run in `root`, with
/// the options and the call on the image of the first, parsed as `standard`.
#[allow(clippy::too_many_arguments, reason = "the inputs of both callers")]
fn wp343_run_in(
    root: &Path,
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    every_edited: bool,
    rebuilt: Option<&str>,
    options: &[&str],
    standard: &str,
    on_image: &dyn Fn(&Path, &Path),
) -> (String, Value, Value) {
    wp343_run_standard(root, tag, standard, files, tus, every_edited, rebuilt, options, on_image)
}

/// [`wp343_run_in`] at the C++ standard `standard`.
#[allow(clippy::too_many_arguments, reason = "the inputs of its caller and the standard")]
fn wp343_run_standard(
    root: &Path,
    tag: &str,
    standard: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    every_edited: bool,
    rebuilt: Option<&str>,
    options: &[&str],
    on_image: &dyn Fn(&Path, &Path),
) -> (String, Value, Value) {
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    if let Some(r) = rebuilt {
        fs::create_dir_all(src.join(r)).unwrap();
    }
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), tus, standard);
    let migrate_store = root.join("migrate-store");
    let verify_store = root.join("verify-store");
    let (patch, vfs, decl, summary, report) = (
        root.join("final.patch"),
        root.join("vfs.json"),
        root.join("declared.decl"),
        root.join("summary.json"),
        root.join("verify-report.json"),
    );
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--store", &migrate_store),
        ("--patch", &patch),
        ("--vfs", &vfs),
        ("--declared", &decl),
        ("--summary", &summary),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    if let Some(r) = rebuilt {
        args.extend([OsString::from("--rebuilt"), src.join(r).into()]);
    }
    args.extend(os(options));
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: migrate run: {out}\n{err}");
    let patch_text = fs::read_to_string(&patch).unwrap_or_default();
    wp343_compile_image_standard(tag, standard, &src, &vfs, tus, &patch_text);
    on_image(&src, &vfs);
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--store", &verify_store),
        ("--owned", &src),
        ("--readonly", &dep),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: parse: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let summary = json::parse(&fs::read(&summary).unwrap()).unwrap();
    let Some(ov_hex) = get_str(&summary, "overlay") else {
        assert!(!every_edited, "{tag}: no image: {summary:?}");
        return (patch_text, Value::Null, summary);
    };
    let ov_id = Digest::from_hex(ov_hex).unwrap();
    wp343_publish_overlay(&migrate_store, &verify_store, &ov_id);
    let Some(Value::Array(units)) = get_field(&summary, "units") else { panic!("{tag}: units") };
    let ids: Vec<_> = units
        .iter()
        .filter(|unit| get_field(unit, "edited") == Some(&Value::Bool(true)))
        .map(|unit| get_str(unit, "observer").unwrap())
        .collect();
    if every_edited {
        assert_eq!(ids.len(), tus.len(), "{tag}: every TU is edited: {summary:?}");
    } else if ids.is_empty() {
        return (patch_text, Value::Null, summary);
    }
    let selection = root.join("verify-observers");
    fs::write(&selection, ids.join("\n")).unwrap();
    let mut args = os(&["verify", "--round", "1", "--findings", "1000", "-j", "1"]);
    args.extend(["--plan".into(), plan.into(), "--overlay".into(), ov_id.to_string().into()]);
    for (flag, path) in [
        ("--store", verify_store.as_path()),
        ("--declared", &decl),
        ("--harness-selection", &selection),
        ("--report", &report),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert!(matches!(code, 0 | 1), "{tag}: verify: {out}\n{err}");
    fs::write(root.join("verify-output.txt"), out).unwrap();
    (patch_text, json::parse(&fs::read(&report).unwrap()).unwrap(), summary)
}

/// The read-only part of `legacy` that stays: nine members, so the first eight
/// declared before any directive (the fact's sample) are all stayers.
const WP343_DEP: &str = "#pragma once\nnamespace legacy {\n\
    int d1(); int d2(); int d3(); int d4(); int d5(); int d6(); int d7(); int d8();\n\
    int dep_anchor();\n}\n";
/// The owned part of `legacy` that moves.
const WP343_OWN: &str =
    "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n}\n";

/// The report verified every selected observer.
fn wp343_verified(tag: &str, report: &Value, patch: &str) {
    let observers = get_field(report, "observers").unwrap();
    assert_eq!(get_str(report, "verdict"), Some("verified"), "{tag}: {report:?}\n{patch}");
    assert_eq!(get_u64(observers, "verified"), get_u64(observers, "selected"), "{tag}");
}

/// WP-343 (`spec/verify.md` §8, a dropped nomination): a directive at
/// translation-unit scope that reaches only stayers, while the movers' view is
/// declared before it, is paired. Kept alone it named only the stayers' part
/// (`removed <using_directive legacy>`, `added <using_directive legacy (the part
/// the rule leaves)>`).
#[test]
fn wp343_tu_directive_reaching_only_stayers_is_paired() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\n}\n";
    let (patch, report) = wp343_run(
        "stayers-only",
        &[
            ("dep/keep.h", dep),
            ("own.h", WP343_OWN),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\n\
                 namespace legacy {\nint owned_fn() { return 1; }\n}\n\
                 int user() { return dep_anchor(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(patch.contains("\n+using namespace legacy; using namespace ::acme;\n"), "{patch}");
    assert!(!patch.contains("namespace acme { }"), "{patch}");
    wp343_verified("stayers-only", &report, &patch);
}

/// WP-343: no observer shows the movers' view before the directive (the first
/// eight members of `legacy` declared before it are stayers): at translation-unit
/// scope the image directive is written behind its guard, an empty opening of
/// `acme`, and every lookup through the directive resolves as before.
#[test]
fn wp343_tu_directive_without_the_movers_view_is_guarded() {
    let (patch, report) = wp343_run(
        "guarded",
        &[
            ("dep/keep.h", WP343_DEP),
            ("own.h", WP343_OWN),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\n\
                 namespace legacy {\nint owned_fn() { return 1; }\n}\n\
                 int user() { return owned_fn() + dep_anchor(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(
        patch.contains("\n+using namespace legacy; namespace acme { } using namespace ::acme;\n"),
        "{patch}"
    );
    // The use through the directive is kept: the pair serves it.
    assert!(patch.contains(" int user() { return owned_fn() + dep_anchor(); }"), "{patch}");
    wp343_verified("guarded", &report, &patch);
}

/// WP-343, nested namespaces: the nominee `legacy::sys` has a read-only part and an
/// owned part; its guard opens `acme` and `acme::sys`.
#[test]
fn wp343_nested_nominee_is_guarded() {
    let dep = "#pragma once\nnamespace legacy {\nnamespace sys {\n\
        int d1(); int d2(); int d3(); int d4(); int d5(); int d6(); int d7(); int d8();\n\
        int dep_sys();\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\n\
        namespace sys { int owned_sys(); }\n}\n";
    let (patch, report) = wp343_run(
        "nested",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy::sys;\n\
                 namespace legacy { namespace sys { int owned_sys() { return 1; } } }\n\
                 int user() { return owned_sys() + dep_sys(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(
        patch.contains(
            "\n+using namespace legacy::sys; namespace acme { namespace sys { } } \
             using namespace ::acme::sys;\n"
        ),
        "{patch}"
    );
    wp343_verified("nested", &report, &patch);
}

/// WP-343, a directive in a header: decided once for the file, over both
/// includers (one defines the mover, one only uses a stayer); both verify.
#[test]
fn wp343_directive_in_a_header_is_guarded_for_every_includer() {
    let (patch, report) = wp343_run(
        "header",
        &[
            ("dep/keep.h", WP343_DEP),
            ("own.h", WP343_OWN),
            ("uses.h", "#pragma once\n#include \"own.h\"\nusing namespace legacy;\n"),
            (
                "a.cpp",
                "#include \"uses.h\"\nnamespace legacy { int owned_fn() { return 1; } }\n\
                 int user() { return owned_fn() + dep_anchor(); }\n",
            ),
            ("b.cpp", "#include \"uses.h\"\nint user2() { return dep_anchor(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
    assert!(
        patch.contains(
            "--- uses.h\n+++ uses.h\n@@ -1,3 +1,3 @@\n #pragma once\n #include \"own.h\"\n\
             -using namespace legacy;\n+using namespace legacy; namespace acme { } using namespace ::acme;\n"
        ),
        "{patch}"
    );
    wp343_verified("header", &report, &patch);
}

/// WP-343, a directive in a function body: block scope writes nothing in the
/// digest (`spec/landed/digest/WP-141.md` §3, row 9), and a pair there would
/// change the body, so it is kept and its uses are requalified one by one.
#[test]
fn wp343_directive_in_a_function_body_is_kept() {
    let (patch, report) = wp343_run(
        "block",
        &[
            ("dep/keep.h", WP343_DEP),
            ("own.h", WP343_OWN),
            (
                "a.cpp",
                "#include \"own.h\"\nnamespace legacy { int owned_fn() { return 1; } }\n\
                 int user() {\n  using namespace legacy;\n  return owned_fn() + dep_anchor();\n}\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(!patch.contains("using namespace ::acme"), "{patch}");
    assert!(patch.contains("+  return ::acme::owned_fn() + dep_anchor();"), "{patch}");
    wp343_verified("block", &report, &patch);
}

/// WP-343 known limit: a directive inside another namespace with no movers' view
/// before it cannot carry a guard there (an opening of `::acme` cannot be written
/// inside `other`), so it is kept and verify reports the dropped nomination.
#[test]
fn wp343_known_limit_directive_in_a_namespace_without_the_movers_view_is_kept() {
    let (patch, report) = wp343_run(
        "in-namespace",
        &[
            ("dep/keep.h", WP343_DEP),
            ("own.h", WP343_OWN),
            (
                "a.cpp",
                "#include \"own.h\"\nnamespace legacy { int owned_fn() { return 1; } }\n\
                 namespace other {\nusing namespace legacy;\n\
                 int user() { return owned_fn() + dep_anchor(); }\n}\n",
            ),
        ],
        &["a.cpp"],
    );
    assert!(!patch.contains("using namespace ::acme"), "{patch}");
    let Some(Value::Array(groups)) = get_field(get_field(&report, "findings").unwrap(), "groups")
    else {
        panic!("{report:?}")
    };
    let names: Vec<_> = groups.iter().map(|g| (get_str(g, "kind"), get_str(g, "name"))).collect();
    assert_eq!(
        names,
        [
            (Some("removed"), Some("other::<using_directive legacy>")),
            (Some("added"), Some("other::<using_directive legacy (the part the rule leaves)>")),
        ],
        "{patch}"
    );
}

/// The read-only part of `legacy::sys` (and `legacy::sys::fs`) for the block
/// directive cases: it stays.
const WP343_SYS_DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\n\
    namespace sys {\nint stays_sys();\nnamespace fs { int stays_fs(); }\n}\n}\n";

/// WP-343, a block-scope directive's target in a moved function: the target is
/// looked up from the moved holder, where the image's `acme` comes first, so as
/// written it would no longer find its nominee (Kiln's route records: each
/// component's found namespace; the openings' placement: not declared on the
/// holder's side). The nominee is declared on one side only, so the target is
/// written toward it directly, and every lookup through it resolves as before.
fn wp343_block_target(tag: &str, files: &[(&str, &str)], respelled: &str) {
    let mut all = vec![("dep/keep.h", WP343_SYS_DEP)];
    all.extend_from_slice(files);
    let (patch, report) = wp343_run(tag, &all, &["a.cpp"]);
    assert!(patch.contains(&format!("\n+  using namespace {respelled};\n")), "{patch}");
    wp343_verified(tag, &report, &patch);
}

/// An unqualified target (`using namespace sys;`) in an out-of-line member of a
/// class that moves: from `acme::W::f` no `sys` is found at all.
#[test]
fn wp343_block_directive_unqualified_target_in_a_moved_member_is_respelled() {
    wp343_block_target(
        "block-unqualified",
        &[
            (
                "own.h",
                "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\n\
                 struct W { static int f(); };\n}\n",
            ),
            (
                "a.cpp",
                "#include \"own.h\"\nint legacy::W::f() {\n  using namespace sys;\n\
                 return stays_sys();\n}\n",
            ),
        ],
        "::legacy::sys",
    );
}

/// A qualified target (`using namespace sys::fs;`) in an out-of-line member of a
/// class that moves, while part of `sys` moves too: from `acme::W::f`, `sys` finds
/// `acme::sys`, which has no `fs` (the `TarWriter.cpp` shape).
#[test]
fn wp343_block_directive_qualified_target_in_a_moved_member_is_respelled() {
    wp343_block_target(
        "block-qualified",
        &[
            (
                "own.h",
                "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\n\
                 namespace sys { int moving_sys(); }\nstruct W { static int f(); };\n}\n",
            ),
            (
                "a.cpp",
                "#include \"own.h\"\n\
                 namespace legacy { namespace sys { int moving_sys() { return 2; } } }\n\
                 int legacy::W::f() {\n  using namespace sys::fs;\n  return stays_fs();\n}\n",
            ),
        ],
        "::legacy::sys::fs",
    );
}

/// A function defined in an opening of `legacy` in a `.cpp` that moves: its body's
/// target is looked up from `acme`.
#[test]
fn wp343_block_directive_in_a_moved_function_in_a_cpp_is_respelled() {
    wp343_block_target(
        "block-cpp-function",
        &[
            (
                "own.h",
                "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\n\
                 namespace sys { int moving_sys(); }\nint g();\n}\n",
            ),
            (
                "a.cpp",
                "#include \"own.h\"\nnamespace legacy {\n\
                 namespace sys { int moving_sys() { return 2; } }\n\
                 int g() {\n  using namespace sys::fs;\n  return stays_fs();\n}\n}\n\
                 int user() { return legacy::g(); }\n",
            ),
        ],
        "::legacy::sys::fs",
    );
}

/// An inline function in a header that moves: the header's target is written
/// once for every includer.
#[test]
fn wp343_block_directive_in_a_moved_inline_function_in_a_header_is_respelled() {
    wp343_block_target(
        "block-header-inline",
        &[
            (
                "own.h",
                "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\n\
                 namespace sys { int moving_sys(); }\n\
                 inline int h() {\n  using namespace sys::fs;\n  return stays_fs();\n}\n}\n",
            ),
            (
                "a.cpp",
                "#include \"own.h\"\n\
                 namespace legacy { namespace sys { int moving_sys() { return 2; } } }\n\
                 int user() { return legacy::h(); }\n",
            ),
        ],
        "::legacy::sys::fs",
    );
}

#[path = "migrate_run/wp250_publication.rs"]
mod wp250_publication;

#[path = "migrate_run/wp351_relative_directive.rs"]
mod wp351_relative_directive;

#[path = "migrate_run/wp361_dir_residue.rs"]
mod wp361_dir_residue;

#[path = "migrate_run/wp492_directives.rs"]
mod wp492_directives;

#[path = "migrate_run/wp366_tier1_gstr.rs"]
mod wp366_tier1_gstr;

#[path = "migrate_run/wp378_namespace_pin.rs"]
mod wp378_namespace_pin;

#[path = "migrate_run/wp379_rebuilt_pair.rs"]
mod wp379_rebuilt_pair;

#[path = "migrate_run/wp382_macro_line.rs"]
mod wp382_macro_line;

#[path = "migrate_run/wp387_head_sites.rs"]
mod wp387_head_sites;

#[path = "migrate_run/wp388_injected_base.rs"]
mod wp388_injected_base;

#[path = "migrate_run/wp390_line_neutral.rs"]
mod wp390_line_neutral;

#[path = "migrate_run/wp391_nested_attempt_place.rs"]
mod wp391_nested_attempt_place;

#[path = "migrate_run/wp394_nested_rule.rs"]
mod wp394_nested_rule;

#[path = "migrate_run/wp396_only.rs"]
mod wp396_only;

#[path = "migrate_run/wp397_policy_asked.rs"]
mod wp397_policy_asked;

#[path = "migrate_run/wp397_witness_e2e.rs"]
mod wp397_witness_e2e;

#[path = "migrate_run/residue_budget.rs"]
mod residue_budget;

#[path = "migrate_run/wp406_paired_routes.rs"]
mod wp406_paired_routes;

#[path = "migrate_run/wp255_witness_census.rs"]
mod wp255_witness_census;

#[path = "migrate_run/wp269_nested_opening.rs"]
mod wp269_nested_opening;

#[path = "migrate_run/wp269_macro_opening.rs"]
mod wp269_macro_opening;

#[path = "migrate_run/wp190_old_directive.rs"]
mod wp190_old_directive;

#[path = "migrate_run/wp217_placement.rs"]
mod wp217_placement;

#[path = "migrate_run/wp256_observed_unit.rs"]
mod wp256_observed_unit;

#[path = "migrate_run/split_moving_declarators.rs"]
mod split_moving_declarators;

#[path = "migrate_run/unwritten_roots.rs"]
mod unwritten_roots;

#[path = "migrate_run/block_scope_names.rs"]
mod block_scope_names;

#[path = "migrate_run/found_through_a_class.rs"]
mod found_through_a_class;
#[path = "migrate_run/judged_runs.rs"]
mod judged_runs;
#[path = "migrate_run/refused_opening_reports.rs"]
mod refused_opening_reports;
#[path = "migrate_run/refused_openings.rs"]
mod refused_openings;
#[path = "migrate_run/refused_openings_judged.rs"]
mod refused_openings_judged;
#[path = "migrate_run/refused_openings_shared.rs"]
mod refused_openings_shared;

#[path = "migrate_run/closure_gap.rs"]
mod closure_gap;

#[path = "migrate_run/pair_presence.rs"]
mod pair_presence;

#[path = "migrate_run/s2_linkage_identity.rs"]
mod s2_linkage_identity;

#[path = "migrate_run/wp264_adl_bringer.rs"]
mod wp264_adl_bringer;

/// M-4 writes one keyed body edit. Overlay verification must observe the
/// operator at both expansions of that edit.
#[test]
fn m4_operator_using_overlay_verifies_every_landing() {
    let src = "namespace legacy::detail {
    enum class E { One = 1 };
    constexpr E operator~(E value) { return value; }
}
#define ENABLE() using ::legacy::detail::operator~;
namespace legacy::first { ENABLE() }
namespace legacy::second { ENABLE() }
";
    let tag = "m4-operator-using-overlay";
    let (patch, report, summary) = wp343_run_edited(tag, &[("m.cpp", src)], &["m.cpp"], true);
    assert!(patch.contains("\n+#define ENABLE() using ::acme::detail::operator~;\n"), "{patch}");
    assert_eq!(get_u64(&summary, "macro_edited_t2"), Some(1));
    wp343_verified(tag, &report, &patch);
    let spellings = get_field(&report, "spellings").unwrap();
    assert_eq!(get_u64(spellings, "obligations"), Some(1), "{spellings:?}");
    assert_eq!(get_u64(spellings, "passed"), Some(1), "{spellings:?}");
}

#[test]
fn m4_identifier_using_overlay_verifies_every_landing() {
    let src = "#include <type_traits>
namespace legacy::detail {
    enum class E { One = 1 };
    template <typename E, typename = std::enable_if_t<std::is_enum_v<E>>>
    constexpr bool any(E value) { return value != static_cast<E>(0); }
}
#define ENABLE() using ::legacy::detail::any;
namespace legacy::first { ENABLE() static_assert(any(detail::E::One)); }
namespace legacy::second { ENABLE() }
";
    let tag = "m4-identifier-using-overlay";
    let (patch, report, summary) = wp343_run_edited(tag, &[("m.cpp", src)], &["m.cpp"], true);
    assert!(patch.contains("\n+#define ENABLE() using ::acme::detail::any;\n"), "{patch}");
    assert_eq!(get_u64(&summary, "macro_edited_t2"), Some(1));
    wp343_verified(tag, &report, &patch);
    let spellings = get_field(&report, "spellings").unwrap();
    assert_eq!(get_u64(spellings, "obligations"), Some(1), "{spellings:?}");
    assert_eq!(get_u64(spellings, "passed"), Some(1), "{spellings:?}");
}

#[test]
fn m4_operator_using_after_a_converted_directive_pair() {
    let src = "namespace legacy {
namespace detail {
enum class E { One = 1 };
constexpr E operator~(E value) { return value; }
}
int moves() { return 1; }
}
using namespace legacy;
#define ENABLE() using ::legacy::detail::operator~;
namespace api { ENABLE() }
";
    let tag = "m4-operator-using-converted-pair";
    let (patch, report, summary) = wp343_run_edited(
        tag,
        &[
            ("dep/nested.h", "namespace legacy::nested { int stays(); }\n"),
            ("dep.cpp", "#include \"dep/nested.h\"\n"),
            ("m.cpp", src),
        ],
        &["m.cpp", "dep.cpp"],
        false,
    );
    assert!(patch.contains("\n+using namespace ::acme;\n"), "{patch}");
    assert!(patch.contains("\n+#define ENABLE() using ::acme::detail::operator~;\n"), "{patch}");
    assert_eq!(get_u64(&summary, "macro_edited_t2"), Some(1));
    wp343_verified(tag, &report, &patch);
}

#[test]
fn m4_operator_using_with_paired_root_and_nested_retarget() {
    let src = "#include \"dep/stays.h\"
namespace legacy {
namespace detail {
enum class E { One = 1 };
constexpr E operator~(E value) { return value; }
}
namespace moving { int marker() { return 0; } }
}
using namespace legacy;
using namespace legacy::moving;
#define ENABLE() using ::legacy::detail::operator~;
namespace api { ENABLE() }
int use() { return marker() + keep(); }
";
    let tag = "m4-operator-using-nested-retarget";
    let (patch, report, summary) = wp343_run_edited(
        tag,
        &[
            ("dep/stays.h", "namespace legacy { inline int keep() { return 2; } }\n"),
            ("m.cpp", src),
        ],
        &["m.cpp"],
        true,
    );
    assert!(
        patch.contains("\n+using namespace legacy; namespace acme { } using namespace ::acme;\n"),
        "{patch}"
    );
    assert!(patch.contains("\n+using namespace acme::moving;\n"), "{patch}");
    assert!(patch.contains("\n+#define ENABLE() using ::acme::detail::operator~;\n"), "{patch}");
    assert_eq!(get_u64(&summary, "macro_edited_t2"), Some(1));
    wp343_verified(tag, &report, &patch);
}

#[path = "migrate_run/pin_adoption.rs"]
mod pin_adoption;

#[path = "migrate_run/requal_chains.rs"]
mod requal_chains;

#[path = "migrate_run/block_scope_links.rs"]
mod block_scope_links;
#[path = "migrate_run/preferred_type.rs"]
mod preferred_type;

#[path = "migrate_run/wp276_reader_veto.rs"]
mod wp276_reader_veto;

#[path = "migrate_run/wp463_withdraw.rs"]
mod wp463_withdraw;

#[path = "migrate_run/wp469_using_overload_set.rs"]
mod wp469_using_overload_set;

#[path = "migrate_run/wp476_passes.rs"]
mod wp476_passes;
#[path = "migrate_run/wp530_forwarders.rs"]
mod wp530_forwarders;

#[path = "migrate_run/wp499_readers.rs"]
mod wp499_readers;

#[path = "migrate_run/wp539_using_definition.rs"]
mod wp539_using_definition;

#[path = "migrate_run/wp547_stringized_unknown.rs"]
mod wp547_stringized_unknown;

#[path = "migrate_run/wp567_member_qualifier.rs"]
mod wp567_member_qualifier;

#[path = "migrate_run/wp569_held_in_a_lambda.rs"]
mod wp569_held_in_a_lambda;

#[path = "migrate_run/wp569_limits.rs"]
mod wp569_limits;

#[path = "migrate_run/wp532.rs"]
mod wp532;

#[path = "migrate_run/wp557_using_shadow.rs"]
mod wp557_using_shadow;

#[path = "migrate_run/wp580_using_enum.rs"]
mod wp580_using_enum;
#[path = "migrate_run/wp630_block_scope.rs"]
mod wp630_block_scope;
#[path = "migrate_run/wp630_definition_proposals.rs"]
mod wp630_definition_proposals;
#[path = "migrate_run/wp630_flipped_value.rs"]
mod wp630_flipped_value;
#[path = "migrate_run/wp630_kept_root.rs"]
mod wp630_kept_root;
#[path = "migrate_run/wp630_kiln_pin.rs"]
mod wp630_kiln_pin;
#[path = "migrate_run/wp630_known_base.rs"]
mod wp630_known_base;
#[path = "migrate_run/wp630_type_first.rs"]
mod wp630_type_first;
#[path = "migrate_run/wp652_placed_class.rs"]
mod wp652_placed_class;
#[path = "migrate_run/wp652_signature.rs"]
mod wp652_signature;
#[path = "migrate_run/wp734_block_class.rs"]
mod wp734_block_class;
#[path = "migrate_run/wp802_macro_root.rs"]
mod wp802_macro_root;

#[path = "migrate_run/wp474_rollback.rs"]
mod wp474_rollback;

#[path = "migrate_run/wp474_gate.rs"]
mod wp474_gate;

#[path = "migrate_run/friend_first.rs"]
mod friend_first;
#[path = "migrate_run/unplanned_reader.rs"]
mod unplanned_reader;
#[path = "migrate_run/wp553_changed.rs"]
mod wp553_changed;
#[path = "migrate_run/wp631_friend.rs"]
mod wp631_friend;

#[path = "migrate_run/wp610_keys.rs"]
mod wp610_keys;

#[path = "migrate_run/wp610_equal_texts.rs"]
mod wp610_equal_texts;

#[path = "migrate_run/wp610_many_readers.rs"]
mod wp610_many_readers;

#[path = "migrate_run/wp636_found_apart.rs"]
mod wp636_found_apart;

#[path = "migrate_run/wp636_library.rs"]
mod wp636_library;

#[path = "migrate_run/wp636_local_comparisons.rs"]
mod wp636_local_comparisons;

#[path = "migrate_run/wp636_mixed.rs"]
mod wp636_mixed;

#[path = "migrate_run/wp636_programs.rs"]
mod wp636_programs;

#[path = "migrate_run/wp636_proposals.rs"]
mod wp636_proposals;

#[path = "migrate_run/wp636_rejected_readers.rs"]
mod wp636_rejected_readers;

#[path = "migrate_run/one_loop.rs"]
mod one_loop;
#[path = "migrate_run/one_pass.rs"]
mod one_pass;
#[path = "migrate_run/outcome_digest.rs"]
mod outcome_digest;
#[path = "migrate_run/wp636_stays.rs"]
mod wp636_stays;
#[path = "migrate_run/wp942_one_pass.rs"]
mod wp942_one_pass;

#[path = "migrate_run/derived_rows.rs"]
mod derived_rows;
#[path = "migrate_run/wp609_gate.rs"]
mod wp609_gate;

#[path = "migrate_run/alias_holds.rs"]
mod alias_holds;
#[path = "migrate_run/alias_targets.rs"]
mod alias_targets;
#[path = "migrate_run/defaulted_comparison.rs"]
mod defaulted_comparison;
#[path = "migrate_run/relative_targets.rs"]
mod relative_targets;
#[path = "migrate_run/wp623_unedited.rs"]
mod wp623_unedited;

#[path = "migrate_run/using_enum.rs"]
mod using_enum;

#[path = "migrate_run/back_out.rs"]
mod back_out;
#[path = "migrate_run/changed_callee.rs"]
mod changed_callee;
#[path = "migrate_run/closed_world_limits.rs"]
mod closed_world_limits;
#[path = "migrate_run/could_find_rows.rs"]
mod could_find_rows;
#[path = "migrate_run/differing_rows.rs"]
mod differing_rows;
#[path = "migrate_run/emitted_ends.rs"]
mod emitted_ends;
#[path = "migrate_run/emitted_images.rs"]
mod emitted_images;
#[path = "migrate_run/emitted_outside.rs"]
mod emitted_outside;
#[path = "migrate_run/emitted_owners.rs"]
mod emitted_owners;
#[path = "migrate_run/emitted_proposals.rs"]
mod emitted_proposals;
#[path = "migrate_run/emitted_rows.rs"]
mod emitted_rows;
#[path = "migrate_run/emitted_texts.rs"]
mod emitted_texts;
#[path = "migrate_run/emitted_unlisted.rs"]
mod emitted_unlisted;
#[path = "migrate_run/equal_undecided.rs"]
mod equal_undecided;
#[path = "migrate_run/kept_callee.rs"]
mod kept_callee;
#[path = "migrate_run/kept_name_paths.rs"]
mod kept_name_paths;
#[path = "migrate_run/lost_calls.rs"]
mod lost_calls;
#[path = "migrate_run/no_moved_name.rs"]
mod no_moved_name;
#[path = "migrate_run/refused.rs"]
mod refused;

#[path = "migrate_run/computed_include.rs"]
mod computed_include;
#[path = "migrate_run/header_included_twice.rs"]
mod header_included_twice;
#[path = "migrate_run/tag_heads.rs"]
mod tag_heads;
#[path = "migrate_run/wp780_class_allocation.rs"]
mod wp780_class_allocation;

/// Pin attribution belongs to the fold, including one that published no writes.
fn fold_census(summary: &Value) -> Option<&Value> {
    let last = rounds_of(summary).last()?;
    last.get("attempted").or_else(|| summary.get("stayer_census"))
}

fn assert_unpublished(summary: &Value, stop: &str) -> u64 {
    assert_eq!(get_str(summary, "stop_reason"), Some(stop));
    assert_eq!(get_field(summary, "overlay"), Some(&Value::Null));
    let sides = summary.get("sides").unwrap();
    assert_eq!(sides.get("movers").unwrap().as_array().unwrap(), &[]);
    let census = summary.get("stayer_census").unwrap();
    let n = get_u64(census, "stayers").unwrap();
    assert!(strs(sides, "stayers").len() as u64 >= n);
    assert_eq!(get_u64(census, "movers"), Some(0));
    if n > 0 {
        assert_eq!(census.get("moved_pct"), Some(&Value::Float(0.0)));
    }
    assert_eq!(get_u64(census.get("by_rule").unwrap(), &format!("stop:{stop}")), Some(n));
    assert_eq!(census.get("pinned_by_class"), Some(&Value::Object(vec![])));
    let last = rounds_of(summary).last().unwrap();
    assert_eq!((get_u64(last, "movers"), get_u64(last, "stayers")), (Some(0), Some(n)));
    n
}

#[test]
fn wp496_capped_fold_withholds_all_three_owned_units() {
    for (tag, options, stop) in [
        ("plain", &["--max-rounds", "1"][..], "max_rounds"),
        ("judge", &["--max-rounds", "1", "--judge-rounds", "10"], "max_rounds"),
        ("pins", &["--max-pins", "0"], "max_pins"),
        ("success", &[], "refusal_free"),
        ("invalid", &["--max-rounds", "0"], "usage"),
    ] {
        let root = test_root(&format!("wp496-{tag}"));
        let src = root.join("src");
        fs::create_dir(&src).unwrap();
        fs::write(src.join("a.cpp"), "namespace legacy{int x,y;} namespace legacy{int z;}\n")
            .unwrap();
        let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["a.cpp"]);
        fs::write(root.join("policy"), "stay legacy::x\n").unwrap();
        let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
        for (k, p) in [
            ("--db", cdb),
            ("--owned", src),
            ("--store", root.join("store")),
            ("--policy", root.join("policy")),
            ("--patch", root.join("patch")),
            ("--summary", root.join("summary")),
            ("--rounds-dir", root.join("rounds")),
        ] {
            args.push(k.into());
            args.push(p.into());
        }
        args.extend(os(options));
        let (code, stdout, stderr) = run_slip_env(&args, Some("1"));
        if stop == "usage" {
            assert_eq!(code, 2);
            assert!(!root.join("summary").exists() && !root.join("patch").exists());
            continue;
        }
        assert_eq!(code, 0, "{stdout} {stderr}");
        let summary = json::parse(&fs::read(root.join("summary")).unwrap()).unwrap();
        let patch = fs::read(root.join("patch")).unwrap();
        let sides = summary.get("sides").unwrap();
        let last = rounds_of(&summary).last().unwrap();
        if tag == "success" {
            assert!(!patch.is_empty());
            assert_eq!((strs(sides, "movers").len(), strs(sides, "stayers").len()), (1, 2));
            assert_eq!(
                summary.get("stayer_census").unwrap().get("moved_pct"),
                Some(&Value::Float(33.3))
            );
            assert!(last.get("attempted").is_none());
            assert!(!stdout.contains("moved 0/"));
        } else {
            assert!(patch.is_empty());
            assert!(stdout.contains(&format!("moved 0/3 ({stop})")));
            assert_eq!(assert_unpublished(&summary, stop), 3);
            assert_eq!(strs(sides, "stayers").len(), 3);
            assert_eq!(get_u64(last.get("attempted").unwrap(), "movers"), Some(2));
            assert_eq!(get_u64(&summary, "pin_budget"), Some(1));
            assert_eq!(
                &json::parse(&fs::read(root.join("rounds/round-1.json")).unwrap()).unwrap(),
                last
            );
        }
    }
}

#[test]
fn wp496_failed_reader_keeps_other_readers_owned_and_local_units() {
    let root = test_root("wp496-survey");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    for name in ["a.cpp", "b.cpp"] {
        fs::write(src.join(name), "namespace legacy { static int local; inline int shared; }\n")
            .unwrap();
    }
    fs::write(src.join("bad.cpp"), "namespace legacy { int missing;\n").unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["a.cpp", "b.cpp", "bad.cpp"]);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (k, p) in [
        ("--db", cdb),
        ("--owned", src),
        ("--store", root.join("store")),
        ("--summary", root.join("summary")),
    ] {
        args.push(k.into());
        args.push(p.into());
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 1, "{out} {err}");
    let summary = json::parse(&fs::read(root.join("summary")).unwrap()).unwrap();
    assert_eq!(assert_unpublished(&summary, "fold_error"), 3);
    assert_eq!(strs(summary.get("sides").unwrap(), "stayers").len(), 3);
    assert!(rounds_of(&summary)[0].get("attempted").is_none());
}

#[test]
fn wp496_move_request_is_held_by_the_stop() {
    let root = test_root("wp496-policy");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("a.cpp"), "namespace legacy{int x,y;} namespace legacy{int z;}\n").unwrap();
    let summary =
        run_migrate(&root, &src, &["a.cpp"], Some("stay legacy::x\nmoves legacy::z\n"), Some(1));
    assert_eq!(assert_unpublished(&summary, "max_rounds"), 3);
    let entries = summary.get("policy").unwrap().as_array().unwrap();
    let asked = entries.iter().find(|e| get_str(e, "asked") == Some("move")).unwrap();
    assert_eq!(get_u64(asked, "achieved"), Some(0));
    let held = &asked.get("held").unwrap().as_array().unwrap()[0];
    assert_eq!(get_str(held, "rule"), Some("stop"));
    assert_eq!(get_str(held, "arm"), Some("max_rounds"));
}

#[test]
fn wp496_fold_error_survey_leaves_out_read_only_dependencies() {
    for bad in [false, true] {
        let root = test_root(if bad { "wp496-dep-bad" } else { "wp496-dep-ok" });
        let src = root.join("src");
        let dep = root.join("dep");
        fs::create_dir(&src).unwrap();
        fs::create_dir(&dep).unwrap();
        fs::write(dep.join("ro.h"), "namespace legacy { inline int dep() { return 1; } }\n")
            .unwrap();
        fs::write(
            src.join("a.cpp"),
            "#include \"../dep/ro.h\"\nnamespace legacy { int x; int y() { return dep(); } }\n",
        )
        .unwrap();
        let mut tus = vec!["a.cpp"];
        if bad {
            fs::write(src.join("bad.cpp"), "namespace legacy { int missing;\n").unwrap();
            tus.push("bad.cpp");
        }
        let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &tus);
        let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
        for (k, p) in [
            ("--db", cdb),
            ("--owned", src),
            ("--readonly", dep),
            ("--store", root.join("store")),
            ("--summary", root.join("summary")),
        ] {
            args.push(k.into());
            args.push(p.into());
        }
        let (code, out, err) = run_slip_env(&args, Some("1"));
        assert_eq!(code, i32::from(bad), "{out} {err}");
        let summary = json::parse(&fs::read(root.join("summary")).unwrap()).unwrap();
        let c = summary.get("stayer_census").unwrap();
        assert_eq!(get_u64(c, "movers").unwrap() + get_u64(c, "stayers").unwrap(), 2);
        if bad {
            assert_eq!(assert_unpublished(&summary, "fold_error"), 2);
        }
    }
}

#[test]
fn wp496_patch_failure_preserves_the_last_round() {
    let root = test_root("wp496-patch-failure");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("a.cpp"), "namespace legacy { int x; }\n").unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["a.cpp"]);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (k, p) in [
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--store", root.join("store")),
        ("--summary", root.join("summary")),
        ("--rounds-dir", root.join("rounds")),
        ("--patch", src),
    ] {
        args.push(k.into());
        args.push(p.into());
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_ne!(code, 0, "{out} {err}");
    assert!(!root.join("summary").exists());
    let last = json::parse(&fs::read(root.join("rounds/round-1.json")).unwrap()).unwrap();
    assert_eq!(get_str(&last, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(&last, "movers"), Some(1));
}

#[path = "migrate_run/body_prefix_offered.rs"]
mod body_prefix_offered;
#[path = "migrate_run/guide_constraint_rows.rs"]
mod guide_constraint_rows;
#[path = "migrate_run/qualified_operators.rs"]
mod qualified_operators;
#[path = "migrate_run/trait_builtin_constrained.rs"]
mod trait_builtin_constrained;
#[path = "migrate_run/wp526.rs"]
mod wp526;
#[path = "migrate_run/wp526_engine.rs"]
mod wp526_engine;
#[path = "migrate_run/wp783_using_from_macro.rs"]
mod wp783_using_from_macro;

#[path = "migrate_run/failed_lookup.rs"]
mod failed_lookup;
#[path = "common/failed_lookup.rs"]
mod failed_lookup_programs;

#[path = "migrate_run/reexported_destination_name.rs"]
mod reexported_destination_name;
#[path = "migrate_run/wp791_friend_outside.rs"]
mod wp791_friend_outside;
#[path = "migrate_run/wp820_holds.rs"]
mod wp820_holds;
#[path = "migrate_run/wp827_friend_lines.rs"]
mod wp827_friend_lines;

#[path = "migrate_run/c_linkage_in_unnamed_namespace.rs"]
mod c_linkage_in_unnamed_namespace;
#[path = "migrate_run/conflict_list.rs"]
mod conflict_list;
#[path = "migrate_run/conflict_resolutions.rs"]
mod conflict_resolutions;
#[path = "migrate_run/dependent_callee.rs"]
mod dependent_callee;
#[path = "migrate_run/destructor_qualifier.rs"]
mod destructor_qualifier;
#[path = "migrate_run/empty_parts.rs"]
mod empty_parts;
#[path = "migrate_run/expansion_error_place.rs"]
mod expansion_error_place;
#[path = "migrate_run/friend_block_5751.rs"]
mod friend_block_5751;
#[path = "migrate_run/front_end_fix_6863.rs"]
mod front_end_fix_6863;
#[path = "migrate_run/global_name_paths.rs"]
mod global_name_paths;
#[path = "migrate_run/included_unnamed_units.rs"]
mod included_unnamed_units;
#[path = "migrate_run/item_symbols.rs"]
mod item_symbols;
#[path = "migrate_run/list_equal_rows.rs"]
mod list_equal_rows;
#[path = "migrate_run/look_past.rs"]
mod look_past;
#[path = "migrate_run/look_past_keys.rs"]
mod look_past_keys;
#[path = "migrate_run/macro_written_unit.rs"]
mod macro_written_unit;
#[path = "migrate_run/made_guide_unit.rs"]
mod made_guide_unit;
#[path = "migrate_run/name_gaps.rs"]
mod name_gaps;
#[path = "migrate_run/namespace_collision.rs"]
mod namespace_collision;
#[path = "migrate_run/openings_not_written.rs"]
mod openings_not_written;
#[path = "migrate_run/plan_gaps.rs"]
mod plan_gaps;
#[path = "migrate_run/printed_name_spaces.rs"]
mod printed_name_spaces;
#[path = "migrate_run/refused_units.rs"]
mod refused_units;
#[path = "migrate_run/refuted_name_holds.rs"]
mod refuted_name_holds;
#[path = "migrate_run/run_progress.rs"]
mod run_progress;
#[path = "migrate_run/spelling_query.rs"]
mod spelling_query;
#[path = "migrate_run/static_init_5584.rs"]
mod static_init_5584;
#[path = "migrate_run/static_texts_5584.rs"]
mod static_texts_5584;
#[path = "migrate_run/steps_file.rs"]
mod steps_file;
#[path = "migrate_run/tried_candidates.rs"]
mod tried_candidates;
#[path = "migrate_run/unnamed_namespace_uses.rs"]
mod unnamed_namespace_uses;
#[path = "migrate_run/unreached_asm.rs"]
mod unreached_asm;
#[path = "migrate_run/unsearched_places.rs"]
mod unsearched_places;

#[path = "migrate_run/wp989_literal_then_macro.rs"]
mod wp989_literal_then_macro;
#[path = "migrate_run/written_stays.rs"]
mod written_stays;
