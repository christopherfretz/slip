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
    let dir_s = dir.to_string_lossy();
    let cc = compiler.to_string_lossy();
    let mut entries = Vec::new();
    for f in files {
        let abs = format!("{dir_s}/{f}");
        entries.push(format!(
            "  {{\"directory\": \"{dir_s}\", \"file\": \"{abs}\", \"arguments\": [\"{cc}\", \"-std=c++20\", \"-I{dir_s}\", \"-c\", \"{abs}\"]}}"
        ));
    }
    let db = dir.join("compile_commands.json");
    fs::write(&db, format!("[\n{}\n]\n", entries.join(",\n"))).unwrap();
    db
}

fn run_slip_env(args: &[OsString], harness: Option<&str>) -> (i32, String, String) {
    let mut cmd = proc::program(slip_bin());
    cmd.args(args);
    cmd.env_remove("SLIP_HARNESS");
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
    let mut clang = oracle::oracle().link();
    clang.arg("-std=c++20");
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
    fs::write(&dep_keep, "#pragma once\nnamespace legacy {\nint dep_anchor();\n}\n").unwrap();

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
    //    whose stayer is spelled by a macro expansion, so no stayer run covers it
    //    (WP-300, 194r §2.3: a plain stayer would wrap) -> refused
    //    `stay_not_honoured` in round 1, pinned in round 2 -> unedited with refusal.
    let refused_tu = src.join("refused_tu.cpp");
    fs::write(
        &refused_tu,
        "#include \"dep/keep.h\"\n#define DECL(n) int n();\nnamespace legacy {\nDECL(dep_anchor)\nint local_mover() { return 3; }\n}\n",
    )
    .unwrap();

    // 4. `clang_rejected`: WP-394's alias chain to a namespace that moves
    //    whole: the uses are respelled through the new name and the alias is
    //    kept, naming a namespace that no longer exists. Keep a real Clang
    //    rejection here. (WP-405: WP-320 SF-3's paired directive that still
    //    named `legacy`, the shape before, now refuses
    //    `projection_directive_edit` and its image compiles.)
    let clang_rej_tu = src.join("clang_rejected_tu.cpp");
    fs::write(
        &clang_rej_tu,
        "namespace legacy {\ninline int cr_fn() { return 4; }\n}\n\
         namespace L = legacy;\nnamespace M = L;\n\
         int cr_caller() { return L::cr_fn() + M::cr_fn() - 8; }\n",
    )
    .unwrap();

    // 5. The old WP-328 rejection now compiles with WP-329's certified
    //    unrooted declarator. Verify still detects the changed alias target.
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

    // 6. Was `verify_rejected`: the two-view ADL arrival (design 227r §0.4 P4,
    //    pending WP-196; `relocate_render`'s `adl_hold_rv_p6`): a dependency's
    //    `acme` has a using-declaration of `ext::ops::operator|`, so once `S`
    //    moves into `acme` its member initializer's `ext::ex | ext::ey` finds that
    //    operator by ADL instead of the built-in one. Clang accepts (exit 0), and
    //    verify caught `mismatch`. WP-405: Kiln's projection refuses the unit
    //    whole (`QualifierUnstable`), so round 1 pins `S`, which stays, and the
    //    unit is not edited: refused before verify, never wrong.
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

    // Verify 2 rounds ran: round 1 refused `stay_not_honoured` and pinned; round 2 was refusal-free.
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
    assert_eq!(get_str(&r2, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(&r2, "stay_not_honoured"), Some(0));
    // WP-295 (conv-plan-2 §2): round 1's H-F root is a refused site, and the pin
    // it offers is H-F's alone; round 2 refuses nothing. WP-405: round 1 also
    // refuses `legacy::S` (outcome 6, one per-use pin).
    let r1_sites = [
        ("spell_rejected", 1),
        ("spell_rejected:kiln_qualifier_unstable", 1),
        ("stay_not_honoured", 1),
    ];
    assert_eq!(site_fields(&r1), site_fields_of(&r1_sites, &[], 0, [1, 1, 1]));
    assert_eq!(site_fields(&r2), site_fields_of(&[], &[], 0, [0, 0, 0]));

    // Patch and VFS overlay were written in exact expected formats.
    let patch_text = fs::read_to_string(&patch_path).unwrap();
    assert!(patch_text.contains("ok_tu.cpp"), "patch={patch_text}");
    assert!(patch_text.contains("acme"), "patch={patch_text}");
    assert!(!patch_text.contains("unchanged_tu.cpp"), "patch={patch_text}");
    assert!(!patch_text.contains("refused_tu.cpp"), "patch={patch_text}");
    assert!(patch_text.contains("+Box<int> legacy::vfs::f()"), "patch={patch_text}");

    let vfs_val = json::parse(&fs::read(&vfs_path).unwrap()).unwrap();
    assert_eq!(get_u64(&vfs_val, "version"), Some(0));

    let summary = json::parse(&fs::read(&summary_path).unwrap()).unwrap();
    assert_eq!(get_u64(&summary, "rounds_run"), Some(2));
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
    assert_eq!(get_field(find_unit("clang_rejected_tu.cpp"), "edited"), Some(&Value::Bool(true)));
    assert_eq!(get_field(find_unit("certified_tu.cpp"), "edited"), Some(&Value::Bool(true)));
    assert_eq!(get_field(find_unit("verify_rejected_tu.cpp"), "edited"), Some(&Value::Bool(false)));
    let vr_reasons = strs(find_unit("verify_rejected_tu.cpp"), "refusal_reasons");
    assert!(vr_reasons.iter().any(|r| r == "spell_rejected"), "{vr_reasons:?}");
    assert!(
        !strs(find_unit("certified_tu.cpp"), "final_refusal_reasons")
            .iter()
            .any(|reason| reason == "rq_unemitted")
    );
    let Some(Value::Array(rq_rounds)) = get_field(find_unit("certified_tu.cpp"), "round_evidence")
    else {
        panic!("missing requalification evidence");
    };
    let last = rq_rounds.last().unwrap();
    assert_eq!(get_u64(get_field(last, "rq_emitted").unwrap(), "spell_s"), Some(2));
    assert_eq!(get_u64(get_field(last, "rq_dropped").unwrap(), "spell_s"), None);
    let Some(Value::Array(rq_rounds)) =
        get_field(find_unit("clang_rejected_tu.cpp"), "round_evidence")
    else {
        panic!("missing requalification evidence for the rejected image");
    };
    let last = rq_rounds.last().unwrap();
    // Both uses through the alias chain respelled `acme::cr_fn`.
    assert_eq!(get_u64(get_field(last, "rq_emitted").unwrap(), "spell_m"), Some(2));
    assert_eq!(get_u64(get_field(last, "rq_dropped").unwrap(), "spell_m"), None);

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
    assert_eq!(clang_check(&ok_tu, true).0, Some(0), "ok_tu must compile cleanly on post-image");
    assert_eq!(clang_check(&certified_tu, false).0, Some(0));
    assert_eq!(clang_check(&certified_tu, true).0, Some(0), "WP-329's spelling must compile");
    assert_eq!(
        clang_check(&verify_rej_tu, true).0,
        Some(0),
        "verify_rejected_tu must compile cleanly (silent fallback)"
    );
    assert_eq!(clang_check(&clang_rej_tu, false).0, Some(0));
    let (status, diagnostic) = clang_check(&clang_rej_tu, true);
    assert_eq!(status, Some(1), "{diagnostic}");
    assert!(diagnostic.contains("error: expected namespace name"), "{diagnostic}");

    // Parse and verify the three edited observers (WP-405: `verify_rejected_tu.cpp`
    // is parsed too, though not edited). The migration survey already
    // checked the two unedited pre-images.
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
            "clang_rejected_tu.cpp".into(),
            "--only".into(),
            "certified_tu.cpp".into(),
            "--only".into(),
            "verify_rejected_tu.cpp".into(),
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
    assert_eq!(v_code, 1, "expected not_verified (exit 1): out={v_out} err={v_err}");

    let rep = json::parse(&fs::read(&report_path).unwrap()).unwrap();
    assert_eq!(strs(&rep, "selected_observers"), ids);
    assert_eq!(
        strs(&rep, "accepting_observers"),
        [get_str(find_unit("ok_tu.cpp"), "observer").unwrap()]
    );
    assert_eq!(get_u64(get_field(&rep, "observers").unwrap(), "selected"), Some(3));
    let Value::Array(not_ver) = get_field(&rep, "not_verified").unwrap() else {
        panic!("missing not_verified in verify report");
    };
    let not_ver_state = |suffix: &str| -> Option<String> {
        not_ver
            .iter()
            .find(|e| get_str(e, "main").is_some_and(|m| m.ends_with(suffix)))
            .and_then(|e| get_str(e, "state").map(str::to_owned))
    };
    assert_eq!(not_ver_state("ok_tu.cpp"), None, "ok_tu must verify cleanly");
    assert_eq!(not_ver_state("certified_tu.cpp").as_deref(), Some("mismatch"));
    let Some(Value::Array(findings)) = get_field(get_field(&rep, "findings").unwrap(), "groups")
    else {
        panic!("missing verify findings");
    };
    assert!(findings.iter().any(|finding| {
        get_str(finding, "kind") == Some("changed")
            && get_str(finding, "name") == Some("legacy::route")
            && get_u64(finding, "observers") == Some(1)
            && get_str(finding, "first").is_some_and(|file| file.ends_with("/certified_tu.cpp"))
    }));
    // WP-405: unedited, so not selected (main: `mismatch`).
    assert_eq!(not_ver_state("verify_rejected_tu.cpp"), None);
    assert_eq!(
        not_ver_state("clang_rejected_tu.cpp").as_deref(),
        Some("not_parsed"),
        "clang_rejected_tu must fail post-image parse in slip verify (never accepted!)"
    );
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

    fs::write(dep.join("keep.h"), "#pragma once\nnamespace legacy {\nint dep_anchor();\n}\n")
        .unwrap();
    // The stayer is spelled by a macro expansion, so the root cannot wrap
    // (WP-300) and round 1 refuses: a second round is needed and the cap stops it.
    fs::write(
        src.join("mixed.cpp"),
        "#include \"dep/keep.h\"\n#define DECL(n) int n();\nnamespace legacy {\nDECL(dep_anchor)\nint local_mover() { return 1; }\n}\n",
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
    for a in ["--from", "legacy", "--to", "acme", "--owned"] {
        args.push(a.into());
    }
    args.push(src.into());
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
// map and are edited alongside the healthy observer. The same plan then reuses
// its surveys for a selection of the two readers alone (T10), and T9 repeats
// the no-edit outcome with the healthy observer.
#[test]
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
    let first_started = survey_started();
    let readers = run_migrate_plan(
        root,
        src,
        "--plan",
        same_plan,
        &files,
        Some(DESIGN_11_INSTANTIATION_STAYS),
        None,
    );
    let survey = get_field(get_field(&readers, "phases").unwrap(), "survey").unwrap();
    assert_eq!(get_u64(survey, "peak_rss_max"), Some(0), "both surveys are reused");
    assert_eq!(get_u64(survey, "peak_rss_sum"), Some(0));
    assert_eq!(survey_started(), first_started);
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
    fs::write(&policy, format!("stay legacy::s()\nstay legacy::sys::k()\n{extra_policy}")).unwrap();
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
///
/// WP-405: the refusal is a named Kiln limit (WP-5160). `legacy` and
/// `legacy::sys` each keep a part (`s`, `k`) and lose a part (`m`, `j`), so
/// `using namespace sys;` (found through `using namespace legacy;`) is a
/// directive whose nominee is split, and Kiln's projection refuses the use of
/// `j()` through it `kiln_qualifier_unstable`. Pinning `j` does not cure it.
/// (Before WP-405 the refusals were `inline_view`, a branch WP-405 deleted.)
/// When WP-5160 lands, this fixture needs another refusal Kiln keeps.
fn r_loop_shared() -> &'static RLoop {
    static RUNS: std::sync::OnceLock<RLoop> = std::sync::OnceLock::new();
    RUNS.get_or_init(|| {
        let root = test_root("rloop");
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(
            src.join("h.h"),
            "#pragma once\nnamespace legacy {\ninline int s() { return 0; }\n\
             namespace sys { inline int k() { return 2; } }\n}\n",
        )
        .unwrap();
        fs::write(
            src.join("a.cpp"),
            "#include \"h.h\"\nnamespace legacy {\ninline int m() { return 1; }\n\
             namespace sys { inline int j() { return 3; } }\n}\n\
             using namespace legacy;\nusing namespace sys;\n\
             inline int u() { return m() + s() + k() + j(); }\n",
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
        let stopping = run_r_loop(&root, ("--plan", plan), "stop", "stay legacy::sys::j()\n", None);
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

/// A Kiln request that a test's shape waits on (WP-405): the request and the
/// Kiln codes of its `spell_rejected` refusals.
#[derive(Clone, Copy)]
struct Held {
    request: &'static str,
    codes: &'static [&'static str],
}

/// Group 1: a directive whose nominee keeps a part on each side.
const WP5160: Held = Held { request: "Kiln WP-5160", codes: &["kiln_qualifier_unstable"] };
/// Group 1 in a header whose includers see different images of the nominee:
/// one unit refuses `QualifierUnstable`, another `UnsupportedForm`.
const WP5160_MIXED: Held =
    Held { request: "Kiln WP-5160", codes: &["kiln_qualifier_unstable", "kiln_unsupported_form"] };
/// Group 3: the split-segments session refused whole.
const WP5162: Held = Held { request: "Kiln WP-5162", codes: &["kiln_no_evidence"] };
/// Group 4: a landing inside a stringizing argument.
const WP5161: Held = Held { request: "Kiln WP-5161", codes: &["kiln_landing_stringized"] };
/// `NoEvidence` for one spelling in a session Kiln builds: not yet a request.
const NO_EVIDENCE: Held = Held { request: "Kiln, unfiled", codes: &["kiln_no_evidence"] };
/// Group 4: a relative head next to a pasted terminal.
const WP5163: Held = Held { request: "Kiln WP-5163", codes: &["kiln_landing_pasted"] };
/// Group 6: the out-of-line definition of a mover in a split namespace.
const WP5168: Held = Held { request: "Kiln WP-5168", codes: &["kiln_qualifier_unstable"] };
/// A name in a moving template's signature expression (`DependentName`): not
/// yet a request (Kiln to say whether it is its answer or a gap).
const SIGNATURE: Held = Held { request: "Kiln, unfiled", codes: &["kiln_dependent_name"] };
/// Group 1, an added (WP-351) directive: Kiln cannot nominate its projected
/// namespace (`DirectiveNomination`).
const WP5160_ADDED: Held = Held { request: "Kiln WP-5160", codes: &["kiln_directive_nomination"] };
/// A qualifier written in a replacement list whose anchor is an argument
/// (`InsideMacroInvocation`): not yet a request.
const INSIDE_MACRO: Held =
    Held { request: "Kiln, unfiled", codes: &["kiln_inside_macro_invocation"] };
/// Group 2: a nested rule has no projection input.
const WP5164: Held = Held { request: "Kiln WP-5164", codes: &["projection_rule_not_simple"] };

/// The Kiln codes of every round's `spell_rejected` sub-reasons
/// (`spell_rejected:<code>[,<code>]`), sorted and deduplicated.
fn spell_codes(summary: &Value) -> Vec<String> {
    let mut codes: Vec<String> = rounds_of(summary)
        .iter()
        .filter_map(|r| match get_field(r, "sites_by_reason") {
            Some(Value::Object(sites)) => Some(sites),
            _ => None,
        })
        .flatten()
        .filter_map(|(key, _)| key.strip_prefix("spell_rejected:"))
        .flat_map(|codes| codes.split(','))
        .map(str::to_owned)
        .collect();
    codes.sort();
    codes.dedup();
    codes
}

/// WP-405: the run is refused, writes nothing, and its `spell_rejected`
/// refusals carry exactly `held`'s codes: a shape Kiln does not answer yet.
/// Returns true, so a held test returns before its expectation, which is
/// main's and applies again when the request lands. Its refusal is then gone,
/// this panics naming the request, and the hold is removed.
fn held_by_kiln(tag: &str, summary: &Value, held: Held) -> bool {
    let shown = format!("{tag}: held by {} ({:?}): {summary:?}", held.request, held.codes);
    assert_eq!(get_str(summary, "plan_state"), Some("refused"), "{shown}");
    assert_eq!(get_field(summary, "overlay"), Some(&Value::Null), "{shown}");
    assert_eq!(spell_codes(summary), held.codes, "{shown}");
    true
}

/// WP-405: `slip migrate run` (`legacy` to `acme`) over `files` with `policy`,
/// the first file the one unit, as the end-to-end helpers run it before they
/// verify; returns the summary, for a held test's [`held_by_kiln`].
fn migrate_summary(tag: &str, files: &[(&str, &str)], policy: &str) -> Value {
    migrate_patch(tag, files, policy).0
}

/// As [`migrate_summary`], with the run's patch.
fn migrate_patch(tag: &str, files: &[(&str, &str)], policy: &str) -> (Value, String) {
    let (_root, summary, patch) = migrate_units(tag, files, &[files[0].0], policy);
    (summary, patch)
}

/// [`migrate_patch`] with `units` as the translation units; also the case's
/// scratch root, whose `store/pins-explain.<round>` lists the refused sites.
fn migrate_units(
    tag: &str,
    files: &[(&str, &str)],
    units: &[&str],
    policy: &str,
) -> (case_scratch::Scratch, Value, String) {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    for (rel, text) in files {
        fs::write(src.join(rel), text).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), units);
    let policy_path = root.join("policy");
    fs::write(&policy_path, policy).unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--policy", &policy_path),
        ("--db", &cdb),
        ("--owned", &src),
        ("--store", &root.join("store")),
        ("--declared", &root.join("declared.decl")),
        ("--vfs", &root.join("vfs.json")),
        ("--summary", &root.join("summary.json")),
        ("--patch", &root.join("final.patch")),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    (root, summary, patch)
}

/// WP-405: as [`held_by_kiln`] for a run that completes because the refused
/// sites' units are pinned: the pins' `spell_rejected` classes carry exactly
/// `held`'s codes.
fn pinned_by_kiln(tag: &str, summary: &Value, held: Held) -> bool {
    let shown = format!("{tag}: pinned by {} ({:?}): {summary:?}", held.request, held.codes);
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{shown}");
    assert_eq!(spell_codes(summary), held.codes, "{shown}");
    let census = get_field(summary, "stayer_census").unwrap();
    let Some(Value::Object(classes)) = get_field(census, "pinned_by_class") else { panic!() };
    let classes: Vec<&str> = classes
        .iter()
        .map(|(class, _)| class.as_str())
        .filter(|class| class.starts_with("spell_rejected"))
        .collect();
    let want: Vec<String> = held.codes.iter().map(|c| format!("spell_rejected:{c}")).collect();
    assert_eq!(classes, want, "{shown}");
    true
}

/// R-loop (WP-295): a round whose refusals include a `pin none` site and that
/// still offers a new pin joins it and plans again (the loop stopped at round 1
/// before). Round 2 offers nothing new and stops `pin_none`.
#[test]
fn loop_pin_none_with_new_pins_continues() {
    let fixture = r_loop_shared();
    let (summary, _) = &fixture.continuing;
    let rounds = rounds_of(summary);
    let stops: Vec<&str> = rounds.iter().filter_map(|r| get_str(r, "stop_reason")).collect();
    assert_eq!(stops, ["continue", "pin_none"], "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "pins_added"), Some(1));
    assert_eq!(get_u64(&rounds[1], "pins_added"), Some(0));
    assert_eq!(get_u64(&rounds[1], "pins_total"), Some(1));
    assert_eq!(get_str(summary, "stop_reason"), Some("pin_none"));
    assert_eq!(get_u64(summary, "pins_added"), Some(1));
    // WP-295 (conv-plan-2 §2), WP-405: round 1 refuses `j()` (Kiln WP-5160) with
    // one per-use pin (`j`); round 2, with `j` pinned, refuses it again with no pin
    // to offer (`pin none`).
    let refused = [("spell_rejected", 1), ("spell_rejected:kiln_qualifier_unstable", 1)];
    assert_eq!(site_fields(&rounds[0]), site_fields_of(&refused, &[], 0, [1, 0, 0]), "{summary:?}");
    assert_eq!(
        site_fields(&rounds[1]),
        site_fields_of(&refused, &[("spell_rejected", 1)], 1, [0, 0, 0]),
        "{summary:?}"
    );
    // The pin dump has a line per refused site: cause, reason, file, pins.
    for (round, want) in [
        (1, vec!["site_refused spell_rejected a.cpp pins=1"]),
        (2, vec!["site_refused spell_rejected a.cpp pins=0"]),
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

/// R-loop (WP-295): a round with a `pin none` site and no new pin stops `pin_none`
/// at once.
#[test]
fn loop_pin_none_without_new_pins_stops() {
    let (summary, _) = &r_loop_shared().stopping;
    let rounds = rounds_of(summary);
    assert_eq!(rounds.len(), 1, "{summary:?}");
    assert_eq!(get_str(&rounds[0], "stop_reason"), Some("pin_none"));
    assert_eq!(get_u64(&rounds[0], "pins_added"), Some(0));
    assert_eq!(get_str(summary, "stop_reason"), Some("pin_none"));
    assert_eq!(get_str(summary, "plan_state"), Some("refused"));
}

/// R-loop (WP-295): a set with a blocking refusal is never applied, after either
/// stop: no overlay, no changed file, an empty patch, and the tree as it was.
#[test]
fn loop_never_applies_refused_set() {
    let fixture = r_loop_shared();
    for (tag, (summary, patch)) in [("continue", &fixture.continuing), ("stop", &fixture.stopping)]
    {
        assert_eq!(get_str(summary, "stop_reason"), Some("pin_none"), "{tag}");
        assert_eq!(get_field(summary, "overlay"), Some(&Value::Null), "{tag}");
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
    // Round 1: `s` and `k` stay by policy (S3), `m` and `j` move; round 2 pins `j`.
    assert_eq!(get_u64(&rounds[0], "movers"), Some(2), "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "stayers"), Some(2), "{summary:?}");
    assert_eq!(get_u64(&rounds[1], "movers"), Some(1), "{summary:?}");
    assert_eq!(get_u64(&rounds[1], "stayers"), Some(3), "{summary:?}");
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

/// WP-407: the stay explanation's one lost reach, `dead` from `P`, and its count in the
/// summary.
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
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_u64(&summary, "adl_reach_lost"), Some(1));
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
             int u() { legacy::C c; return c.f() + legacy::only() + legacy::m() + legacy::s(); }\n";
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
            let at = cols[4].trim_start_matches("at=").rsplit('/').next().unwrap_or("");
            format!(
                "{} {} {} {} at={at}",
                cols[0],
                cols[1],
                cols[2],
                cols[3].split(':').next().unwrap()
            )
        })
        .collect();
    assert_eq!(
        lines,
        [
            "S2 declared_only legacy::dead(legacy::P) via=0 at=h.h@0",
            "S2 declared_only legacy::only() via=0 at=h.h@0",
            "S2 declared_only legacy::t<char>(char) via=0 at=h.h@0",
            "S2 member[virtual=0,used=1,incomplete=0] legacy::C via=1 at=h.h@0",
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
    let pins = fs::read_to_string(root.join("store").join("pins-explain.1")).unwrap();
    // Class lines, then site lines (WP-295, conv-plan-2 §2), then pin lines; the class
    // and pin lines sorted.
    let kind = |l: &str| {
        let cols: Vec<&str> = l.split('\t').collect();
        match cols[0] {
            "class" => assert!(cols.len() == 6 && cols[2].starts_with("sites="), "{l}"),
            "site" => assert!(cols.len() == 10 && cols[7].starts_with("pins="), "{l}"),
            "pin" => assert!(cols.len() == 4 && cols[3].starts_with("classes="), "{l}"),
            _ => panic!("{l}"),
        }
        ["class", "site", "pin"].iter().position(|k| *k == cols[0]).unwrap()
    };
    let lines: Vec<(usize, &str)> = pins.lines().map(|l| (kind(l), l)).collect();
    assert!(lines.windows(2).all(|w| w[0].0 <= w[1].0), "{pins}");
    assert!(lines.windows(2).all(|w| w[0].0 != w[1].0 || w[0].0 == 1 || w[0].1 < w[1].1), "{pins}");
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
    const MACRO: &str = "#define OPEN_LEGACY namespace legacy {\nOPEN_LEGACY\n\
        int formatv() { return 0; }\n}\n";
    const NESTED: &str = "namespace legacy {\nnamespace detail {\n\
        #define STAYER int held() { return 0; }\nSTAYER\n\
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
        assert_eq!(rounds.len(), 2, "{tag}: {summary:?}");
        assert_eq!(
            get_u64(&rounds[0], "pins_added"),
            Some(if two { 2 } else { 1 }),
            "{tag}: {summary:?}"
        );
        assert_eq!(get_u64(&rounds[0], "pin_none_files"), Some(0), "{tag}: {summary:?}");
        let pins = fs::read_to_string(root.join("store/pins-explain.1")).unwrap();
        assert!(pins.contains("legacy::sys::g(double)\tpins=1"), "{tag}: {pins}");
        if separate {
            assert!(
                pins.lines().any(|line| line.contains("cure.h") && line.contains("g(double)")),
                "{pins}"
            );
        }
        if two {
            assert!(pins.contains("legacy::sys::h(double)\tpins=1"), "{pins}");
        }
        let stays = fs::read_to_string(root.join("store/stay-explain.2")).unwrap();
        let actual: Vec<_> = stays
            .lines()
            .filter_map(|row| row.strip_prefix("S6\tpin\t"))
            .map(|row| row.split('\t').next().unwrap())
            .collect();
        let want = if two {
            &["legacy::sys::g(double)", "legacy::sys::h(double)"][..]
        } else {
            &["legacy::sys::g(double)"][..]
        };
        assert_eq!(actual, want, "{tag}: {stays}");
        assert!(get_u64(&rounds[1], "movers").is_some_and(|movers| movers >= 3), "{tag}");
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
/// This pins today's outcome through the whole pipeline: the run accepts and
/// applies the set, clang rejects the post-image and `slip verify` reports the
/// unit `not_parsed`, so the harness counts it `clang_rejected`, never `verified`.
/// WP-311 makes `V` stay; this test then changes to the unedited outcome.
#[test]
#[allow(clippy::too_many_lines, reason = "end-to-end migrate + clang + verify of one shape")]
fn p13_mover_defined_in_read_only_file_is_caught_by_clang_and_verify() {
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
    let clangxx = oracle::oracle();
    let cdb = write_cdb(&src, clangxx.as_command_word(), &["u.cpp"]);
    let migrate_store = root.join("migrate-store");
    let verify_store = root.join("verify-store");
    let summary_path = root.join("summary.json");
    let vfs_path = root.join("vfs.json");
    let decl_path = root.join("declared.decl");
    let report_path = root.join("verify-report.json");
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
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let ov_hex = get_str(&summary, "overlay").expect("P13: the set is accepted today");
    let ov_id = Digest::from_hex(ov_hex).unwrap();
    assert_eq!(get_field(unit(&summary, "/u.cpp"), "edited"), Some(&Value::Bool(true)));

    let clang = clangxx
        .compile()
        .args(["-std=c++20", "-fsyntax-only"])
        .arg(format!("-I{}", src.display()))
        .arg("-ivfsoverlay")
        .arg(&vfs_path)
        .arg(&u)
        .output()
        .unwrap();
    let clang_err = String::from_utf8_lossy(&clang.stderr);
    assert_eq!(clang.status.code(), Some(1), "P13: clang must reject the post-image: {clang_err}");
    assert!(clang_err.contains("impl.h:2:43: error: no template named 'V'"), "{clang_err}");

    let (p_code, p_out, p_err) = run_slip_env(
        &[
            "parse".into(),
            "--db".into(),
            cdb.into(),
            "--store".into(),
            verify_store.clone().into(),
            "--owned".into(),
            src.clone().into(),
            "--readonly".into(),
            dep.into(),
            "-j".into(),
            "1".into(),
        ],
        None,
    );
    assert_eq!(p_code, 0, "slip parse failed: out={p_out} err={p_err}");
    let plan_line = p_out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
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
    let observer = get_str(unit(&summary, "/u.cpp"), "observer").unwrap().to_owned();
    let selection = root.join("verify-observers");
    fs::write(&selection, &observer).unwrap();
    let (v_code, v_out, v_err) = run_slip_env(
        &[
            "verify".into(),
            "--plan".into(),
            plan_line.into(),
            "--round".into(),
            "1".into(),
            "--store".into(),
            verify_store.into(),
            "--declared".into(),
            decl_path.into(),
            "--overlay".into(),
            ov_id.to_string().into(),
            "--harness-selection".into(),
            selection.into(),
            "--report".into(),
            report_path.clone().into(),
            "-j".into(),
            "1".into(),
        ],
        Some("1"),
    );
    assert_eq!(v_code, 1, "P13: verify must not accept: out={v_out} err={v_err}");
    let rep = json::parse(&fs::read(&report_path).unwrap()).unwrap();
    assert_eq!(get_str(&rep, "verdict"), Some("not_verified"));
    assert!(strs(&rep, "accepting_observers").is_empty(), "{rep:?}");
    let Some(Value::Array(not_verified)) = get_field(&rep, "not_verified") else {
        panic!("no not_verified: {rep:?}")
    };
    let states: Vec<(&str, &str)> = not_verified
        .iter()
        .map(|e| (get_str(e, "observer").unwrap(), get_str(e, "state").unwrap()))
        .collect();
    assert_eq!(states, [(observer.as_str(), "not_parsed")], "{rep:?}");
}

#[path = "migrate_run/wp329_retained_spelling.rs"]
mod wp329_retained_spelling;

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
        if f.post.content != f.pre.content {
            vstore.publish_blob(&mstore.read_blob(&f.post.content).unwrap().unwrap()).unwrap();
        }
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
    for tu in tus {
        let output = oracle::oracle()
            .compile()
            .args(["-std=c++20", "-fsyntax-only"])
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
    let root = test_root(&format!("wp343-{tag}"));
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    if let Some(r) = rebuilt {
        fs::create_dir_all(src.join(r)).unwrap();
    }
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), tus);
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
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: migrate run: {out}\n{err}");
    let patch_text = fs::read_to_string(&patch).unwrap_or_default();
    wp343_compile_image(tag, &src, &vfs, tus, &patch_text);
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
        // WP-405: a held test checks the Kiln refusal itself (`held_by_kiln`).
        let kiln = get_str(&summary, "plan_state") == Some("refused")
            && spell_codes(&summary).iter().any(|c| c.starts_with("kiln_"));
        assert!(!every_edited || kiln, "{tag}: no image: {summary:?}");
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
///
/// WP-405: the target is Kiln's spelling in the plan's projection, its replaced
/// root (`legacy::sys::fs`, rung 1) where that is certified. The patch is
/// returned for the uses through the directive.
fn wp343_block_target(tag: &str, files: &[(&str, &str)], respelled: &str) -> String {
    let (patch, report) = wp343_run(tag, &wp343_block_files(files), &["a.cpp"]);
    assert!(patch.contains(&format!("\n+  using namespace {respelled};\n")), "{patch}");
    wp343_verified(tag, &report, &patch);
    patch
}

/// `files` with the read-only `dep/keep.h` the block-directive tests share.
fn wp343_block_files<'a>(files: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut all = vec![("dep/keep.h", WP343_SYS_DEP)];
    all.extend_from_slice(files);
    all
}

/// WP-405: the run of a block-directive test whose moved member's out-of-line
/// definition (`int legacy::W::f()`) Kiln does not respell (WP-5168, group 6):
/// round 1 refuses its qualifier and pins `W`, which then stays.
fn wp343_block_held(tag: &str, files: &[(&str, &str)]) -> Value {
    wp343_run_edited(tag, &wp343_block_files(files), &["a.cpp"], false).2
}

/// WP-405: the use through a respelled block directive is written from the
/// root. The projection reads the directive's written text, which from the
/// moved holder no longer finds its nominee, so `stays_fs()` as written is not
/// certified; the rooted path is. Shorter after Kiln WP-5160: a projection that
/// takes the directive's respelling keeps `stays_fs()` as written, and this
/// expectation flips to it.
fn wp343_use_through_the_directive_is_rooted(patch: &str) {
    assert!(
        patch.contains("\n+  return ::legacy::sys::fs::stays_fs();\n"),
        "shorter after Kiln WP-5160 (`stays_fs()` kept):\n{patch}"
    );
}

/// An unqualified target (`using namespace sys;`) in an out-of-line member of a
/// class that moves: from `acme::W::f` no `sys` is found at all.
///
/// WP-405: held by Kiln WP-5168 (group 6). `W` is pinned and nothing moves, so
/// the plan is refused.
#[test]
fn wp343_block_directive_unqualified_target_in_a_moved_member_is_respelled() {
    let files = [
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
    ];
    if held_by_kiln("block-unqualified", &wp343_block_held("block-unqualified", &files), WP5168) {
        return;
    }
    wp343_block_target("block-unqualified", &files, "::legacy::sys");
}

/// A qualified target (`using namespace sys::fs;`) in an out-of-line member of a
/// class that moves, while part of `sys` moves too: from `acme::W::f`, `sys` finds
/// `acme::sys`, which has no `fs` (the `TarWriter.cpp` shape).
///
/// WP-405: held by Kiln WP-5168 (group 6). `W` is pinned and stays, so the
/// directive is not respelled; `moving_sys` moves.
#[test]
fn wp343_block_directive_qualified_target_in_a_moved_member_is_respelled() {
    let files = [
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
    ];
    if pinned_by_kiln("block-qualified", &wp343_block_held("block-qualified", &files), WP5168) {
        return;
    }
    wp343_block_target("block-qualified", &files, "::legacy::sys::fs");
}

/// A function defined in an opening of `legacy` in a `.cpp` that moves: its body's
/// target is looked up from `acme`.
#[test]
fn wp343_block_directive_in_a_moved_function_in_a_cpp_is_respelled() {
    let patch = wp343_block_target(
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
        "legacy::sys::fs",
    );
    wp343_use_through_the_directive_is_rooted(&patch);
}

/// An inline function in a header that moves: the header's target is written
/// once for every includer.
#[test]
fn wp343_block_directive_in_a_moved_inline_function_in_a_header_is_respelled() {
    let patch = wp343_block_target(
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
        "legacy::sys::fs",
    );
    wp343_use_through_the_directive_is_rooted(&patch);
}

#[path = "migrate_run/wp351_relative_directive.rs"]
mod wp351_relative_directive;

#[path = "migrate_run/wp361_dir_residue.rs"]
mod wp361_dir_residue;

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

#[path = "migrate_run/wp405_directive_edits.rs"]
mod wp405_directive_edits;

#[path = "migrate_run/wp396_only.rs"]
mod wp396_only;

#[path = "migrate_run/wp397_policy_asked.rs"]
mod wp397_policy_asked;

#[path = "migrate_run/wp397_witness_e2e.rs"]
mod wp397_witness_e2e;
