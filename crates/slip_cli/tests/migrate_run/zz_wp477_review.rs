//! Review probes for WP-477 (review-315 round 1).
use super::*;

const DEP: &str = "namespace acme { int hook(int); }\n";

fn rows<'a>(object: &'a Value, name: &str) -> &'a [Value] {
    object.get(name).and_then(Value::as_array).unwrap_or(&[])
}

/// The by-outcome judge pass (`--judge-rounds 4`) accepts an image while
/// the fold sees a merge: `hook` must stay, the judged moves still land.
#[test]
fn zz_wp477_judge_path_never_publishes_a_merge() {
    let hook = "namespace legacy { int hook(int x){return x;} }\n";
    let source = format!("{}{hook}", wp438_judge::SOURCE);
    let root = test_root("zz-wp477-judge");
    let summary = wp438_judge::run_with_options(
        &root,
        "4",
        &source,
        "",
        &[("dep/d.h", DEP), ("b.cpp", "#include \"dep/d.h\"\nint user(){return 0;}\n")],
        &[],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    eprintln!("stop={:?} refutations={:?}", get_str(&summary, "stop_reason"), rows(&summary, "refutations"));
    let passes: u64 = rounds_of(&summary)
        .iter()
        .filter_map(|r| get_field(r, "judge_passes").and_then(Value::as_array))
        .map(|p| p.len() as u64)
        .sum();
    eprintln!("judge passes {passes}");
    assert!(!patch.contains("namespace acme { int hook"), "{patch}");
    assert!(
        rows(&summary, "refutations")
            .iter()
            .any(|i| get_str(i, "cause") == Some("ownership_merge")),
        "{summary:?}"
    );
}

/// The merging entity also has an owned header declaration that A includes:
/// the pin holds the entity (both declarations), `spare` still moves.
#[test]
fn zz_wp477_merge_with_owned_header_declaration() {
    let root = test_root("zz-wp477-header");
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    fs::write(src.join("hook.h"), "namespace legacy { int hook(int); }\n").unwrap();
    fs::write(
        src.join("m.cpp"),
        "#include \"hook.h\"\nnamespace legacy { int hook(int x){return x;} }\nnamespace legacy { int spare(){return 0;} }\nint local(){return legacy::hook(2);}\n",
    )
    .unwrap();
    fs::write(src.join("b.cpp"), "#include \"dep/d.h\"\nint read(){return acme::hook(1);}\n").unwrap();
    fs::write(dep.join("d.h"), DEP).unwrap();
    let commands = ["m.cpp", "b.cpp"];
    let db = write_cdb(&src, oracle::oracle().as_command_word(), &commands);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    let summary_path = root.join("summary");
    for (flag, path) in [
        ("--db", &db),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--store", &root.join("store")),
        ("--summary", &summary_path),
        ("--relative-to", &src),
        ("--vfs", &root.join("vfs")),
        ("--patch", &root.join("patch")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let summary = json::parse(&fs::read(&summary_path).unwrap()).unwrap();
    let patch = fs::read_to_string(root.join("patch")).unwrap();
    eprintln!("stop={:?} refutations={:?}\n{patch}", get_str(&summary, "stop_reason"), rows(&summary, "refutations"));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(patch.contains("+namespace acme { int spare()"), "{patch}");
    assert!(!patch.contains("namespace acme { int hook"), "{patch}");
    assert!(
        rows(&summary, "refutations")
            .iter()
            .any(|i| get_str(i, "cause") == Some("ownership_merge")),
        "{summary:?}"
    );
    wp343_compile_image("zz-wp477-header", &src, &root.join("vfs"), &commands, &patch);
}
