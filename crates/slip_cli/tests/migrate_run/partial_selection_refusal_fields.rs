//! Refusal of a partial selection pins `--limit` in the way out, the summary's
//! identity fields against a whole-database run, and an empty patch on a first
//! refused run with no prior patch file.
use super::*;

#[test]
fn partial_selection_refusal_names_limit_and_the_run_it_refused() {
    for mode in ["--judged-control", "--site-ladders"] {
        let root = test_root("partial-sel-fields");
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("m.cpp"), "namespace legacy { int k() { return 7; } }\n").unwrap();
        fs::write(src.join("b.cpp"), "int g() { return 0; }\n").unwrap();
        let db = write_cdb(&src, oracle::oracle().as_command_word(), &["m.cpp", "b.cpp"]);
        let run = |extra: &[&str]| {
            let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
            args.extend(os(&[mode, "--max-rounds", "5"]));
            args.extend(os(extra));
            for (flag, path) in [
                ("--db", db.clone()),
                ("--owned", src.clone()),
                ("--store", root.join("store")),
                ("--summary", root.join("summary.json")),
                ("--patch", root.join("final.patch")),
            ] {
                args.push(flag.into());
                args.push(path.into());
            }
            let (code, _, stderr) = run_slip_env(&args, Some("1"));
            let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
            (code, stderr, summary)
        };
        let (code, stderr, refused) = run(&["--limit", "1"]);
        assert_eq!(code, 2, "{stderr}");
        assert!(stderr.contains("without `--only` (or `--limit`) and choose"), "{stderr}");
        assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap(), "");
        let (code, stderr, whole) = run(&[]);
        assert_eq!(code, 0, "{stderr}");
        for field in ["plan", "tool_slip", "tool_kiln", "max_rounds", "closed_world", "from", "to"]
        {
            assert!(refused.get(field).is_some(), "{field}");
            assert_eq!(refused.get(field), whole.get(field), "{field}");
        }
    }
}
