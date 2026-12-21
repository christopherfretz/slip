//! Review probe: a placement-assumption migrate run whose owned header holds a
//! hidden friend (a friend function defined in its class) and a friend class
//! under `--from`. The survey discover pass must not fail where the full
//! survey succeeds; the run must finish as it does without the discover change.
use std::path::Path;

use super::{Value, fs, get_str, json, oracle, os, run_slip_env, test_root};

fn zz_write_commands(root: &Path, db: &Path, files: &[&Path]) {
    let compiler = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let commands = files.iter().map(|file| {
        let file = file.to_string_lossy().into_owned();
        let arguments = [compiler.clone(), "-std=c++17".to_owned(), "-c".to_owned(), file.clone()]
            .into_iter()
            .map(Value::Str)
            .collect();
        Value::Object(vec![
            ("directory".into(), Value::Str(root.to_string_lossy().into_owned())),
            ("file".into(), Value::Str(file)),
            ("arguments".into(), Value::Array(arguments)),
        ])
    });
    fs::write(db, json::write_pretty(&Value::Array(commands.collect())).unwrap()).unwrap();
}

fn zz_run(placement: bool) -> (i32, String, String, String, String) {
    zz_run_with(placement, false)
}

const ZZ_MACRO_HEADER: &str = "#define WRAP namespace hidden {\n\
WRAP\n\
#undef WRAP\n\
#define WRAP }\n\
WRAP\n\
#define LEGACY_FN(n, v) inline int n() { return v; }\n\
namespace legacy {\n\
struct hc { int v; friend struct partner; friend bool operator==(hc a, hc b) { return a.v == b.v; } };\n\
#if 1\n\
inline int together() { return 4; }\n\
LEGACY_FN(guarded, 5)\n\
#endif\n\
inline int move() { return 1; }\n\
namespace {\n\
int stay() { return 2; }\n\
}\n\
}\n";

fn zz_run_with(placement: bool, macro_fixture: bool) -> (i32, String, String, String, String) {
    let root = test_root(match (placement, macro_fixture) {
        (true, false) => "zz320-friend-pa",
        (false, false) => "zz320-friend-np",
        (true, true) => "zz320-macro-pa",
        (false, true) => "zz320-macro-np",
    });
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let header = src.join("tied.h");
    let first = src.join("first.cpp");
    let db = root.join("compile_commands.json");
    let header_text = if macro_fixture { ZZ_MACRO_HEADER } else { "namespace legacy {\n\
         struct sibling;\n\
         struct hc {\n\
           int v;\n\
           friend struct partner;\n\
           friend bool operator==(hc a, hc b) { return a.v == b.v; }\n\
         };\n\
         inline int move() { return 1; }\n\
         }\n" };
    let header_text = if std::env::var_os("ZZ_NOFRIEND").is_some() {
        header_text.replace(
            "struct hc { int v; friend struct partner; friend bool operator==(hc a, hc b) { return a.v == b.v; } };",
            "struct hc { int v; };\ninline bool operator==(hc a, hc b) { return a.v == b.v; }",
        )
    } else {
        header_text.to_owned()
    };
    fs::write(&header, header_text).unwrap();
    let main_text = if macro_fixture {
        "#include \"tied.h\"\n\
         int main() { legacy::hc a{1}, b{1}; return (a == b) ? legacy::move() + legacy::together() + legacy::guarded() + legacy::stay() - 12 : 1; }\n"
    } else {
        "#include \"tied.h\"\n\
         int main() { legacy::hc a{1}, b{1}; return (a == b) ? legacy::move() - 1 : 1; }\n"
    };
    fs::write(&first, main_text).unwrap();
    zz_write_commands(&src, &db, &[first.as_path()]);
    let store_dir = root.join("store");
    let summary_path = root.join("summary.json");
    let patch_path = root.join("out.patch");
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1", "--closed-world"]);
    if placement {
        args.push("--placement-assumptions".into());
    }
    for (flag, path) in [
        ("--db", db.as_path()),
        ("--owned", src.as_path()),
        ("--store", store_dir.as_path()),
        ("--summary", summary_path.as_path()),
        ("--patch", patch_path.as_path()),
    ] {
        args.extend([flag.into(), path.as_os_str().to_owned()]);
    }
    let (code, stdout, stderr) = run_slip_env(&args, Some("1"));
    let root_s = root.to_string_lossy().into_owned();
    let patch = fs::read_to_string(&patch_path).unwrap_or_default().replace(&root_s, "<root>");
    let stderr = stderr.replace(&root_s, "<root>");
    if let Some(dump) = std::env::var_os("ZZ_DUMP") {
        let dump = std::path::PathBuf::from(dump);
        fs::create_dir_all(&dump).unwrap();
        let tag = format!("{}{}", if macro_fixture { "macro-" } else { "" }, if placement { "pa" } else { "np" });
        let summary_text =
            fs::read_to_string(&summary_path).unwrap_or_default().replace(&root_s, "<root>");
        fs::write(dump.join(format!("{tag}-summary.json")), summary_text).unwrap();
        fs::write(dump.join(format!("{tag}-stderr.txt")), &stderr).unwrap();
        fs::write(dump.join(format!("{tag}.patch")), &patch).unwrap();
    }
    let summary = fs::read(&summary_path)
        .ok()
        .and_then(|b| json::parse(&b).ok())
        .map(|s| {
            let mut out = String::new();
            for k in ["status", "stop_reason", "refusal", "result"] {
                if let Some(v) = get_str(&s, k) {
                    out.push_str(&format!("{k}={v} "));
                }
            }
            out
        })
        .unwrap_or_default();
    (code, stdout, stderr, patch, summary)
}

#[test]
fn zz_review320_hidden_friend_placement_run_matches_plain_run() {
    let (code_np, _, err_np, patch_np, sum_np) = zz_run(false);
    let (code_pa, out_pa, err_pa, patch_pa, sum_pa) = zz_run(true);
    eprintln!("ZZ plain: code={code_np} summary={sum_np}\n{err_np}\nPATCH\n{patch_np}");
    eprintln!("ZZ placement: code={code_pa} summary={sum_pa}\n{out_pa}\n{err_pa}\nPATCH\n{patch_pa}");
    assert_eq!(code_np, 0, "plain run failed: {err_np}");
    assert_eq!(code_pa, 0, "placement run failed: {err_pa}");
    assert!(!err_pa.contains("failed:"), "a placement-run job failed: {err_pa}");
    assert_eq!(patch_pa, patch_np, "placement run patch differs from the plain run");
}

#[test]
fn zz_review320_hidden_friend_macro_fixture_placement_run() {
    let (code_np, _, err_np, patch_np, sum_np) = zz_run_with(false, true);
    let (code_pa, out_pa, err_pa, patch_pa, sum_pa) = zz_run_with(true, true);
    eprintln!("ZZ macro plain: code={code_np} summary={sum_np}\n{err_np}\nPATCH\n{patch_np}");
    eprintln!("ZZ macro placement: code={code_pa} summary={sum_pa}\n{out_pa}\n{err_pa}\nPATCH\n{patch_pa}");
    assert_eq!(code_pa, 0, "placement run failed: {err_pa}");
    assert!(!err_pa.contains("failed:"), "a placement-run job failed: {err_pa}");
}

/// Round 2: the block-scope tie end to end. `legacy::bx` is declared only at
/// block scope in the owned header (no namespace-scope declaration in any
/// owned file), so only the block-scope tie records it. The placement run's
/// survey discover pass must not fail where the full survey succeeds.
#[test]
fn zz_review320r2_block_scope_only_macro_placement_run() {
    let root = test_root("zz320r2-block-only");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let header = src.join("tied.h");
    let first = src.join("first.cpp");
    let db = root.join("compile_commands.json");
    fs::write(
        &header,
        "#define WRAP namespace hidden {\n\
         WRAP\n\
         #undef WRAP\n\
         #define WRAP }\n\
         WRAP\n\
         #define LEGACY_FN(n, v) inline int n() { return v; }\n\
         namespace legacy {\n\
         inline int caller_fn() { extern int bx; return bx; }\n\
         #if 1\n\
         inline int together() { return 4; }\n\
         LEGACY_FN(guarded, 5)\n\
         #endif\n\
         inline int move() { return 1; }\n\
         namespace {\n\
         int stay() { return 2; }\n\
         }\n\
         }\n",
    )
    .unwrap();
    fs::write(
        &first,
        "#include \"tied.h\"\n\
         int main() { return legacy::caller_fn() + legacy::move() + legacy::together() + legacy::guarded() + legacy::stay() - 19; }\n",
    )
    .unwrap();
    zz_write_commands(&src, &db, &[first.as_path()]);
    let store_dir = root.join("store");
    let summary_path = root.join("summary.json");
    let patch_path = root.join("out.patch");
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1", "--closed-world"]);
    args.push("--placement-assumptions".into());
    for (flag, path) in [
        ("--db", db.as_path()),
        ("--owned", src.as_path()),
        ("--store", store_dir.as_path()),
        ("--summary", summary_path.as_path()),
        ("--patch", patch_path.as_path()),
    ] {
        args.extend([flag.into(), path.as_os_str().to_owned()]);
    }
    let (code, stdout, stderr) = run_slip_env(&args, Some("1"));
    let root_s = root.to_string_lossy().into_owned();
    let stderr = stderr.replace(&root_s, "<root>");
    let patch = fs::read_to_string(&patch_path).unwrap_or_default().replace(&root_s, "<root>");
    if let Some(dump) = std::env::var_os("ZZ_DUMP") {
        let dump = std::path::PathBuf::from(dump);
        fs::create_dir_all(&dump).unwrap();
        let summary_text =
            fs::read_to_string(&summary_path).unwrap_or_default().replace(&root_s, "<root>");
        fs::write(dump.join("block-only-summary.json"), summary_text).unwrap();
        fs::write(dump.join("block-only-stderr.txt"), &stderr).unwrap();
        fs::write(dump.join("block-only.patch"), &patch).unwrap();
    }
    eprintln!("ZZ block-only: code={code}\n{stdout}\n{stderr}\nPATCH\n{patch}");
    assert_eq!(code, 0, "placement run failed: {stderr}");
    assert!(!stderr.contains("failed:"), "a placement-run job failed: {stderr}");
    assert!(!stderr.contains("unit_unknown"), "unit_unknown: {stderr}");
}
