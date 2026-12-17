//! Review probe (PR 279): an A7 paste product whose absence one command
//! cannot decide (`MacroNameStatus::Unknown`) must be refused, as a present
//! one is. Shape: `wp248_a7_paste_product_closes_when_absent_and_fails_closed_when_present`,
//! with the unrelated command's macro table tainted by `defined` inside a
//! macro (Kiln answers `Unknown(DerivedTest)` for every name there).
use std::path::Path;

use super::{fs, get_field, get_str, get_u64, json, oracle, os, run_slip_env, test_root};

fn write_db<'a>(
    dir: &Path,
    db: &Path,
    entries: impl IntoIterator<Item = (&'a Path, &'a [&'a str])>,
) {
    let clang = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let dir_s = dir.to_string_lossy();
    let mut rows = Vec::new();
    for (file, flags) in entries {
        let mut args = vec![clang.clone(), "-std=c++17".to_owned(), format!("-I{dir_s}")];
        args.extend(flags.iter().map(|flag| (*flag).to_owned()));
        args.extend(["-c".to_owned(), file.to_string_lossy().into_owned()]);
        let quoted: Vec<_> = args.iter().map(|arg| format!("\"{arg}\"")).collect();
        rows.push(format!(
            "  {{\"directory\": \"{dir_s}\", \"file\": \"{}\", \"arguments\": [{}]}}",
            file.display(),
            quoted.join(", "),
        ));
    }
    fs::write(db, format!("[\n{}\n]\n", rows.join(",\n"))).unwrap();
}

#[test]
fn zz_a7_paste_product_unknown_in_one_command_is_refused() {
    let root = test_root("zz-review-279-a7-unknown");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(
        src.join("port_like.h"),
        "#pragma once\n\
         enum PortSeverity { PORT_INFO = 0, PORT_FATAL = 1 };\n\
         #if !defined(PORT_FLAG)\n\
         #define PORT_FLAG(n) PORT_##n\n\
         #endif\n\
         inline int use_port_log() { return static_cast<int>(PORT_FLAG(FATAL)); }\n",
    )
    .unwrap();
    fs::write(
        src.join("after_port.h"),
        "#pragma once\n#include \"port_like.h\"\nnamespace legacy {\n\
         inline int move() { return 1; }\ninline int stay() { return 2; }\n}\n",
    )
    .unwrap();
    let edit = src.join("edit.cpp");
    let other = src.join("other.cpp");
    fs::write(
        &edit,
        "#include \"after_port.h\"\n\
         int main() { return legacy::move() + legacy::stay() + use_port_log() - 4; }\n",
    )
    .unwrap();
    // `defined` inside a macro: Kiln cannot decide any name's status here.
    fs::write(
        &other,
        "#define ZZ_HAS_Q defined(ZZ_Q)\n#if ZZ_HAS_Q\n#endif\nint unrelated() { return 0; }\n",
    )
    .unwrap();
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::stay()\n").unwrap();
    let db = root.join("compile_commands.json");
    write_db(&src, &db, [(edit.as_path(), &[][..]), (other.as_path(), &[][..])]);

    let summary = root.join("summary.json");
    let patch = root.join("change.patch");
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
    ]);
    for (name, path) in [
        ("--db", db.as_path()),
        ("--owned", src.as_path()),
        ("--policy", policy.as_path()),
        ("--store", &root.join("store")),
        ("--summary", &summary),
        ("--patch", &patch),
        ("--vfs", &root.join("vfs.json")),
    ] {
        args.extend([name.into(), path.as_os_str().to_owned()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let report = json::parse(&fs::read(summary).unwrap()).unwrap();
    let patch = fs::read_to_string(patch).unwrap_or_default();
    let a7 = get_field(get_field(&report, "assumptions").unwrap(), "a7").unwrap();
    let allowed = get_field(a7, "allowed").unwrap().as_array().unwrap();
    let refused = get_field(a7, "refused").unwrap().as_array().unwrap();
    assert!(
        !allowed.iter().any(|v| v == &json::Value::Str("PORT_FATAL".into())),
        "an Unknown paste-product status must not be allowed: {a7:?}"
    );
    assert!(
        refused.iter().any(|row| get_str(row, "name") == Some("PORT_FATAL")),
        "expected PORT_FATAL refused as unknown: {a7:?}"
    );
    assert!(!patch.contains("acme::move()"), "{patch}");
    let _ = get_u64(&report, "pins_added");
}
