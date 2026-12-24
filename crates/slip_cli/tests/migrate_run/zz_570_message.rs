//! The parts of the refusal of a partial selection that no test pins: why a
//! judged run cannot answer, the way out, and the identity fields of its summary.
use super::*;

#[test]
fn zz_570_the_refusal_says_why_and_names_the_way_out() {
    for mode in ["--judged-control", "--site-ladders"] {
        let root = test_root("zz570-message");
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("m.cpp"), "namespace legacy { int k() { return 7; } }\n").unwrap();
        fs::write(src.join("b.cpp"), "int g() { return 0; }\n").unwrap();
        // The plan orders by size, so its first command left out is `z.cpp`.
        fs::write(src.join("z.cpp"), "int z() { return 0; }\n".to_owned() + &"//\n".repeat(99))
            .unwrap();
        let db = write_cdb(&src, oracle::oracle().as_command_word(), &["m.cpp", "b.cpp", "z.cpp"]);
        let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
        args.extend(os(&[mode, "--closed-world", "--only", "m.cpp"]));
        for (flag, path) in [
            ("--db", db),
            ("--owned", src.clone()),
            ("--store", root.join("store")),
            ("--summary", root.join("summary.json")),
        ] {
            args.push(flag.into());
            args.push(path.into());
        }
        let (code, _, stderr) = run_slip_env(&args, Some("1"));
        assert_eq!(code, 2, "{stderr}");
        assert!(stderr.contains("/src/b.cpp)"), "the first by path: {stderr}");
        for part in [
            "a command outside the selection may read an owned file",
            "pass the whole database without `--only`",
            "choose what may change with `--owned`",
        ] {
            assert!(stderr.contains(part), "missing `{part}`: {stderr}");
        }
        let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
        assert_eq!(get_str(&summary, "from"), Some("legacy"));
        assert_eq!(get_str(&summary, "to"), Some("acme"));
        assert_eq!(summary.get("closed_world"), Some(&Value::Bool(true)));
    }
}
