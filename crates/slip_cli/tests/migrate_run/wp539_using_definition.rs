//! WP-539: end-to-end judge and ladder checks on `probes/537-using-definition`.

use slip_model::Plan;
use slip_model::overlay::{Content, Obligation, OverlayFile, SpellingRole};

use super::*;

const PROBE_BEFORE_T_H: &str = "\
namespace old::split { inline int spare(){ return 2; } }
namespace old::split { inline int moved(){return 4;} }
namespace old { struct A {}; struct B {}; struct C {}; namespace sub { B f(C &); } }
";

const PROBE_AFTER_T_H: &str = "\
namespace old::split { inline int spare(){ return 2; } }
namespace acme::split { inline int moved(){return 4;} }
namespace acme { struct A {}; struct B {}; struct C {}; namespace sub { B f(C &); } }  namespace old { using ::acme::A; }   namespace old { using ::acme::C; }   namespace old { using ::acme::B; }   namespace old::sub { using ::acme::sub::f; }
";

const PROBE_M_CPP: &str = "\
#include \"t.h\"
using namespace old;
#include \"gen.inc\"
";

const PROBE_GEN_INC: &str = "\
int i=split::spare();
static A g(C &c) { return A(); }
B sub::f(C &c) { A a; return B(); }
";

const PROBE_B_CPP: &str = "#include \"t.h\"\n";

fn write_probe_tree(src: &Path) {
    fs::create_dir_all(src).unwrap();
    fs::write(src.join("t.h"), PROBE_BEFORE_T_H).unwrap();
    fs::write(src.join("gen.inc"), PROBE_GEN_INC).unwrap();
    fs::write(src.join("m.cpp"), PROBE_M_CPP).unwrap();
    fs::write(src.join("b.cpp"), PROBE_B_CPP).unwrap();
}

fn publish_probe_537_overlay(store_path: &Path, t_path: &Path, m_id: Digest) -> Digest {
    let store = Store::open(store_path, Access::Exclusive).unwrap();
    let pre_end = PROBE_BEFORE_T_H.len() as u64;
    let post_end = PROBE_AFTER_T_H.len() as u64;
    let overlay = Overlay {
        edits: Digest([9; 32]),
        files: vec![OverlayFile {
            path: t_path.as_os_str().as_bytes().to_vec(),
            pre: Content { size: pre_end, content: content_digest(PROBE_BEFORE_T_H.as_bytes()) },
            post: Content {
                size: post_end,
                content: store.publish_blob(PROBE_AFTER_T_H.as_bytes()).unwrap(),
            },
            spans: vec![OverlaySpan { pre_lo: 0, pre_hi: pre_end, post_lo: 0, post_hi: post_end }],
        }],
        spellings: vec![Obligation { file: 0, lo: 0, hi: post_end, key: Digest([7; 32]) }],
        heads: vec![],
        spelling_roles: vec![SpellingRole {
            spelling: 0,
            observer: m_id,
            role: 0,
            pre_lo: 0,
            pre_hi: pre_end,
            candidate_only: true,
        }],
        residue: vec![],
    };
    store.publish_object(Object::Overlay, &overlay.to_bytes()).unwrap()
}

#[test]
fn wp539_probe_537_overlay_judge_rejects_after_image_at_gen_inc() {
    let scratch = test_root("wp539-probe-overlay");
    let root = scratch.path();
    let src = root.join("src");
    let store_path = root.join("store");
    write_probe_tree(&src);

    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["b.cpp", "m.cpp"]);
    let mut parse_args = os(&["parse", "-j", "1"]);
    for (flag, path) in [("--db", &cdb), ("--store", &store_path)] {
        parse_args.extend([flag.into(), path.into()]);
    }
    let (code, stdout, stderr) = run_slip_env(&parse_args, None);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let plan_text = stdout.lines().find_map(|line| line.strip_prefix("plan ")).unwrap().trim();
    let plan_id = Digest::from_hex(plan_text).unwrap();

    let (m_id, selection) = {
        let store = Store::open(&store_path, Access::Shared).unwrap();
        let plan = Plan::from_bytes(&store.read_plan(&plan_id).unwrap().unwrap()).unwrap();
        assert_eq!(plan.observers.len(), 2);
        let m_obs = plan
            .observers
            .iter()
            .find(|o| String::from_utf8_lossy(&o.main.path).ends_with("m.cpp"))
            .unwrap();
        let lines: Vec<String> = plan.observers.iter().map(|o| o.id.to_string()).collect();
        let sel = root.join("observers");
        fs::write(&sel, format!("{}\n", lines.join("\n"))).unwrap();
        (m_obs.id, sel)
    };

    let overlay_id = publish_probe_537_overlay(&store_path, &src.join("t.h"), m_id);

    let report = root.join("report.json");
    let mut verify_args = os(&["verify", "-j", "1", "--plan", plan_text, "--round", "1"]);
    verify_args.extend(["--overlay".into(), overlay_id.to_string().into()]);
    for (flag, path) in
        [("--store", &store_path), ("--harness-selection", &selection), ("--report", &report)]
    {
        verify_args.extend([flag.into(), path.into()]);
    }
    let (code, stdout, stderr) = run_slip_env(&verify_args, Some("1"));
    assert_eq!(code, 1, "{stdout}\n{stderr}");

    let result = json::parse(&fs::read(report).unwrap()).unwrap();
    let failed = get_field(&result, "not_verified").and_then(Value::as_array).unwrap();
    let m_fail = failed
        .iter()
        .find(|row| get_str(row, "observer") == Some(&m_id.to_string()))
        .unwrap_or_else(|| panic!("expected m.cpp in not_verified: {result:?}"));
    assert_eq!(get_str(m_fail, "state"), Some("not_parsed"), "{m_fail:?}");
    let message = get_str(m_fail, "message").unwrap();
    assert!(
        message.contains("gen.inc:3:8:")
            && message.contains(
                "declaration conflicts with target of using declaration already in scope"
            ),
        "unexpected diagnostic message: {message}"
    );
    assert_eq!(get_str(&result, "verdict"), Some("not_verified"), "{result:?}");
    assert!(
        get_field(&result, "accepting_observers").and_then(Value::as_array).unwrap().is_empty(),
        "{result:?}"
    );
    let verdicts = get_field(&result, "migration_verdicts").and_then(Value::as_array).unwrap();
    let m_verdict = verdicts
        .iter()
        .find(|row| get_str(row, "observer") == Some(&m_id.to_string()))
        .unwrap_or_else(|| panic!("missing m.cpp migration verdict in {result:?}"));
    assert_eq!(get_str(m_verdict, "verdict"), Some("unverified"), "{result:?}");
    assert!(
        get_field(m_verdict, "reasons")
            .and_then(Value::as_array)
            .unwrap()
            .contains(&Value::Str("not_parsed".into())),
        "{m_verdict:?}"
    );
}

#[test]
fn wp539_probe_537_migrate_run_with_ladders_never_publishes_invalid_definition() {
    let scratch = test_root("wp539-probe-migrate");
    let root = scratch.path();
    let src = root.join("src");
    write_probe_tree(&src);
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["b.cpp", "m.cpp"]);
    let policy = root.join("policy");
    fs::write(&policy, "stay old::split::spare\n").unwrap();
    let summary_path = root.join("summary.json");
    let patch_path = root.join("final.patch");
    let vfs_path = root.join("vfs.json");
    let mut args = os(&[
        "migrate",
        "run",
        "--from",
        "old",
        "--to",
        "acme",
        "-j",
        "1",
        "--site-ladders",
        "--judge-rounds",
        "10",
    ]);
    for (flag, path) in [
        ("--readonly", src.join("gen.inc")),
        ("--policy", policy),
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--store", root.join("store")),
        ("--summary", summary_path.clone()),
        ("--relative-to", src.clone()),
        ("--patch", patch_path.clone()),
        ("--vfs", vfs_path.clone()),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, stdout, stderr) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    let summary = json::parse(&fs::read(summary_path).unwrap()).unwrap();
    let patch = fs::read_to_string(patch_path).unwrap();
    assert!(
        !patch.contains("using ::acme::sub::f;"),
        "published image must not combine using ::acme::sub::f with unchanged gen.inc definition:\n{patch}\n{summary:?}"
    );
    // Both TUs in the published image must compile cleanly with Clang 19.
    for tu in ["b.cpp", "m.cpp"] {
        let out = oracle::oracle()
            .compile()
            .args(["-std=c++20", "-fsyntax-only", "-ivfsoverlay"])
            .arg(&vfs_path)
            .arg(format!("-I{}", src.display()))
            .arg(src.join(tu))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "clang rejected published {tu}:\n{}\npatch:\n{patch}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
