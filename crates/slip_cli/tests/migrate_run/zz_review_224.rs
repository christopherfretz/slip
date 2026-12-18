//! Review probes for WP-224 (A7 paste products). Not for merge.

use super::{Value, fs, get_field, get_str, json, oracle, os, run_slip_env, test_root};

const REST: &str = "namespace legacy {\nint move() { return 1; }\nnamespace {\n\
                    int stay() { return 2; }\nint other() { return 3; }\n}\n}\n\
                    int main() { return legacy::move() + legacy::stay() + legacy::other() - 6; }\n";

fn write_commands(root: &std::path::Path, db: &std::path::Path, files: &[&std::path::Path]) {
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

/// One closed-world A7 run of `edit.cpp` plus `other.cpp`; returns the summary.
fn run(label: &str, other: &str) -> Value {
    let root = test_root(&format!("zz-review-224-{label}"));
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let edit = format!(
        "#ifndef WP224_PASTE\n#define WP224_PASTE(x) WP224_##x\n#endif\n\
         int WP224_PASTE(FATAL);\n{REST}"
    );
    fs::write(src.join("edit.cpp"), edit).unwrap();
    fs::write(src.join("other.cpp"), other).unwrap();
    let db = root.join("compile_commands.json");
    write_commands(&src, &db, &[&src.join("edit.cpp"), &src.join("other.cpp")]);
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::(anonymous namespace)::stay()\n").unwrap();
    let summary = root.join("summary.json");
    let mut args = os(&[
        "migrate",
        "run",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
        "--closed-world",
        "--placement-assumptions",
        "--placement-paste-products",
    ]);
    for (flag, path) in [
        ("--db", db.as_path()),
        ("--owned", src.as_path()),
        ("--policy", policy.as_path()),
        ("--store", root.join("store").as_path()),
        ("--summary", summary.as_path()),
        ("--patch", root.join("change.patch").as_path()),
    ] {
        args.extend([flag.into(), path.as_os_str().to_owned()]);
    }
    let (status, stdout, stderr) = run_slip_env(&args, Some("1"));
    assert_eq!(status, 0, "{label}: {stdout}\n{stderr}");
    json::parse(&fs::read(summary).unwrap()).unwrap()
}

fn a7_rows<'a>(report: &'a Value, key: &str) -> &'a [Value] {
    let a7 = get_field(get_field(report, "assumptions").unwrap(), "a7").unwrap();
    get_field(a7, key).unwrap().as_array().unwrap()
}

fn used_a7(report: &Value) -> bool {
    get_field(report, "rounds").unwrap().as_array().unwrap().iter().any(|round| {
        get_field(round, "placement_assumptions")
            .is_some_and(|used| get_field(used, "A7-paste-products").is_some())
    })
}

/// A command whose only relation to the product is a conditional test that
/// can FORM the product by a paste (Kiln: `Unknown(DerivedTest)`, not
/// `Present`) must veto it database-wide, as a defining command does.
#[test]
fn zz_a7_unknown_answer_in_another_command_vetoes_the_product() {
    let other = "#define WP224_ON(x) defined(WP224_##x)\n#if WP224_ON(FATAL)\n\
                 int configured();\n#endif\nint unrelated();\n";
    let report = run("derived-test", other);
    let product = "WP224_FATAL";
    let a7 = json::write_pretty(get_field(&report, "assumptions").unwrap()).unwrap();
    assert!(
        !a7_rows(&report, "allowed").contains(&Value::Str(product.to_owned())),
        "derived test: product allowed: {a7}"
    );
    let veto = a7_rows(&report, "refused").iter().find(|r| get_str(r, "name") == Some(product));
    let veto = veto.unwrap_or_else(|| panic!("no veto row: {a7}"));
    let reason = get_str(veto, "reason").unwrap();
    assert!(reason.starts_with("unknown:"), "expected Kiln's Unknown answer: {reason}");
    assert!(!used_a7(&report), "{a7}");
}

/// Control: the same run with a neutral `other.cpp` allows the product.
#[test]
fn zz_a7_control_absent_everywhere_allows_the_product() {
    let report = run("control", "int unrelated();\n");
    assert!(a7_rows(&report, "allowed").contains(&Value::Str("WP224_FATAL".to_owned())));
    assert!(used_a7(&report));
}
