//! Selection in judged modes (`--judged-control` and `--site-ladders`): when
//! `--only` or `--limit` leaves commands of the compilation database unselected,
//! the run stops before the round-0 survey with exit status 2, names the count
//! and first unselected command, explains why, and states the way out (pass the
//! whole database without `--only` and choose what may change with `--owned`).
use super::wp463_ladders::rows;
use super::*;

const FOUR_TUS: [&str; 4] = ["a/a1.cpp", "a/a2.cpp", "b/b.cpp", "b/b2.cpp"];

fn write_four_unit_fixture(root: &Path) -> (PathBuf, PathBuf) {
    let src = root.join("src");
    fs::create_dir_all(src.join("a")).unwrap();
    fs::create_dir_all(src.join("b")).unwrap();
    fs::write(src.join("a/a.h"), "namespace legacy { int f(); }\n").unwrap();
    fs::write(
        src.join("a/a1.cpp"),
        "#include \"a/a.h\"\nnamespace legacy { int f() { return 7; } }\n",
    )
    .unwrap();
    fs::write(src.join("a/a2.cpp"), "#include \"a/a.h\"\nint use_a() { return legacy::f(); }\n")
        .unwrap();
    fs::write(src.join("b/b.cpp"), "#include \"a/a.h\"\nint use_b() { return legacy::f(); }\n")
        .unwrap();
    fs::write(src.join("b/b2.cpp"), "int other() { return 1; }\n").unwrap();
    let db = write_cdb_standard(&src, oracle::oracle().as_command_word(), &FOUR_TUS, "c++23");
    (src, db)
}

fn run_migrate_db_specs(
    root: &Path,
    db_specs: &[OsString],
    owned: &Path,
    extra: &[&str],
) -> (i32, String, String) {
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for db in db_specs {
        args.push("--db".into());
        args.push(db.clone());
    }
    for (flag, path) in [
        ("--owned", owned.to_path_buf()),
        ("--store", root.join("store")),
        ("--rounds-dir", root.join("rounds")),
        ("--summary", root.join("summary.json")),
        ("--patch", root.join("final.patch")),
        ("--vfs", root.join("vfs.json")),
    ] {
        args.push(flag.into());
        args.push(path.into());
    }
    args.extend(os(extra));
    run_slip_env(&args, Some("1"))
}

fn run_migrate(root: &Path, dbs: &[&Path], owned: &Path, extra: &[&str]) -> (i32, String, String) {
    let specs: Vec<OsString> = dbs.iter().map(|p| p.as_os_str().to_os_string()).collect();
    run_migrate_db_specs(root, &specs, owned, extra)
}

fn assert_no_survey_ran(root: &Path) {
    for dir in ["store/shards", "store/runs", "store/logs", "rounds"] {
        let path = root.join(dir);
        assert!(
            !path.exists() || fs::read_dir(&path).unwrap().next().is_none(),
            "expected no survey artifact in {}",
            path.display()
        );
    }
    assert!(
        fs::read_to_string(root.join("final.patch")).unwrap().is_empty(),
        "partial selection must leave an empty patch"
    );
    assert!(!root.join("vfs.json").exists(), "partial selection must not write a VFS");
}

fn assert_all_four_compile_with_vfs(src: &Path, vfs: &Path) {
    for tu in FOUR_TUS {
        let mut clang = oracle::oracle().compile();
        let out = clang
            .arg("-std=c++23")
            .arg("-fsyntax-only")
            .arg("-I")
            .arg(src)
            .arg("-ivfsoverlay")
            .arg(vfs)
            .arg(src.join(tu))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{tu} failed to compile after migration: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// Partial selection (`--only a/` and `--limit 2`) in judged modes stops before
/// the survey with exit status 2, names the unselected count and first
/// unselected command, explains why, names the way out, and records
/// `incomplete_verification` in the summary without reporting a verdict.
#[test]
fn partial_selection_in_judged_modes_stops_before_survey() {
    for (filter_name, filter_args, want_unselected, want_first) in [
        ("only", &["--only", "a/"][..], 2u64, Some("b/b.cpp")),
        ("limit", &["--limit", "2"][..], 2u64, None),
        ("only-none", &["--only", "does-not-match"][..], 4u64, Some("a/a1.cpp")),
    ] {
        for (mode_name, mode_flag) in
            [("engine", "--judged-control"), ("ladders", "--site-ladders")]
        {
            let root = test_root(&format!("partial-{filter_name}-{mode_name}"));
            let (src, db) = write_four_unit_fixture(&root);
            let mut flags = vec![mode_flag];
            flags.extend_from_slice(filter_args);
            let (code, stdout, stderr) = run_migrate(&root, &[&db], &src.join("a"), &flags);
            assert_eq!(code, 2, "{filter_name}/{mode_name}: stdout={stdout}\nstderr={stderr}");
            let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
            let first = get_str(&summary, "first_unselected").expect("first_unselected in summary");
            if let Some(expected_suffix) = want_first {
                assert!(first.ends_with(expected_suffix), "{filter_name}/{mode_name}: {first}");
            } else {
                assert!(
                    Path::new(first).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("cpp")),
                    "{filter_name}/{mode_name}: {first}"
                );
            }
            assert!(
                stderr.contains("incomplete_verification")
                    && stderr.contains(&format!(
                        "{want_unselected} of 4 command(s) of the database not selected"
                    ))
                    && stderr.contains(first)
                    && stderr.contains("--only")
                    && stderr.contains("--owned"),
                "{filter_name}/{mode_name}: stderr={stderr}"
            );
            assert!(
                !stdout.contains("verify_rejected") && !stderr.contains("verify_rejected"),
                "{filter_name}/{mode_name}: must not say verify_rejected"
            );
            assert!(
                !stdout.contains("0 judgment(s)"),
                "{filter_name}/{mode_name}: must not report 0 judgments as a verdict: {stdout}"
            );
            assert!(
                !stderr.contains("runs over nothing"),
                "{filter_name}/{mode_name}: must not emit runs-over-nothing warning: {stderr}"
            );
            assert_no_survey_ran(&root);

            assert_eq!(get_str(&summary, "stop_reason"), Some("incomplete_verification"));
            assert_eq!(get_str(&summary, "plan_state"), Some("incomplete"));
            assert_eq!(get_u64(&summary, "rounds_run"), Some(0));
            assert_eq!(get_u64(&summary, "unselected_commands"), Some(want_unselected));
            assert_eq!(get_u64(&summary, "total_commands"), Some(4));
            assert_eq!(summary.get("overlay"), Some(&Value::Null));
            assert!(rows(&summary, "rounds").is_empty(), "{summary:?}");
            assert!(rows(&summary, "units").is_empty(), "{summary:?}");
            assert!(rows(&summary, "changed_files").is_empty(), "{summary:?}");
        }
    }
}

/// The way out stated by the error message works as written:
/// - whole database + `--owned src` publishes and all 4 commands compile;
/// - whole database + `--owned src/a` publishes no edit and records that
///   `legacy::f()` stays (`S1:dependency`) because `src/b/b.cpp` may not change.
#[test]
fn whole_database_with_owned_way_out_publishes_or_keeps_soundly() {
    for (mode_name, mode_flag) in [("engine", "--judged-control"), ("ladders", "--site-ladders")] {
        // Whole database + --owned src -> publishes and all 4 units compile.
        let root_all = test_root(&format!("wayout-all-{mode_name}"));
        let (src, db) = write_four_unit_fixture(&root_all);
        let (code, stdout, stderr) = run_migrate(&root_all, &[&db], &src, &[mode_flag]);
        assert_eq!(code, 0, "{mode_name} all: stdout={stdout}\nstderr={stderr}");
        let summary = json::parse(&fs::read(root_all.join("summary.json")).unwrap()).unwrap();
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
        let patch = fs::read_to_string(root_all.join("final.patch")).unwrap();
        assert!(!patch.is_empty(), "{mode_name} all: expected non-empty patch");
        assert_all_four_compile_with_vfs(&src, &root_all.join("vfs.json"));

        // Whole database + --owned src/a -> no edit, legacy::f() stays (S1:dependency).
        let root_a = test_root(&format!("wayout-a-{mode_name}"));
        let (src_a, db_a) = write_four_unit_fixture(&root_a);
        let (code, stdout, stderr) = run_migrate(&root_a, &[&db_a], &src_a.join("a"), &[mode_flag]);
        assert_eq!(code, 0, "{mode_name} a: stdout={stdout}\nstderr={stderr}");
        let summary = json::parse(&fs::read(root_a.join("summary.json")).unwrap()).unwrap();
        assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{summary:?}");
        assert!(
            fs::read_to_string(root_a.join("final.patch")).unwrap().is_empty(),
            "{mode_name} a: expected no edit"
        );
        let census = summary.get("stayer_census").unwrap();
        assert_eq!(get_u64(census, "movers"), Some(0), "{census:?}");
        assert_eq!(get_u64(census, "stayers"), Some(1), "{census:?}");
        let stayers = rows(census, "rows");
        assert_eq!(stayers.len(), 1, "{census:?}");
        assert_eq!(get_str(&stayers[0], "name"), Some("legacy::f()"), "{census:?}");
        assert_eq!(get_str(&stayers[0], "rule"), Some("S1:dependency"), "{census:?}");
    }
}

/// Complete selections written in other forms are NOT stopped:
/// `--only` naming every command, two databases, duplicate commands for one
/// file, selection by `--owned` alone, and open-world with every command.
#[test]
fn complete_selections_in_other_forms_are_not_stopped() {
    for (mode_name, mode_flag) in [("engine", "--judged-control"), ("ladders", "--site-ladders")] {
        // 1. --only naming every command (open-world and closed-world).
        for (world_name, world_flag) in [("open", &[][..]), ("closed", &["--closed-world"][..])] {
            let root = test_root(&format!("complete-only-{world_name}-{mode_name}"));
            let (src, db) = write_four_unit_fixture(&root);
            let mut flags = vec![mode_flag, "--only", "a/", "--only", "b/"];
            flags.extend_from_slice(world_flag);
            let (code, stdout, stderr) = run_migrate(&root, &[&db], &src, &flags);
            assert_eq!(code, 0, "{mode_name}/{world_name}: stdout={stdout}\nstderr={stderr}");
            let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
        }

        // 2. Two compilation databases, no --only.
        let root_two = test_root(&format!("complete-two-dbs-{mode_name}"));
        let (src, _) = write_four_unit_fixture(&root_two);
        let dir_s = src.to_string_lossy();
        let cc = oracle::oracle().as_command_word().to_string_lossy();
        let mk_db = |name: &str, files: &[&str]| {
            let entries: Vec<String> = files
                .iter()
                .map(|f| {
                    let abs = format!("{dir_s}/{f}");
                    format!(
                        "  {{\"directory\": \"{dir_s}\", \"file\": \"{abs}\", \"arguments\": [\"{cc}\", \"-std=c++23\", \"-I{dir_s}\", \"-c\", \"{abs}\"]}}"
                    )
                })
                .collect();
            let p = root_two.join(name);
            fs::write(&p, format!("[\n{}\n]\n", entries.join(",\n"))).unwrap();
            p
        };
        let db1 = mk_db("db_a.json", &["a/a1.cpp", "a/a2.cpp"]);
        let db2 = mk_db("db_b.json", &["b/b.cpp", "b/b2.cpp"]);
        let specs = [
            OsString::from(format!("a={}", db1.display())),
            OsString::from(format!("b={}", db2.display())),
        ];
        let (code, stdout, stderr) = run_migrate_db_specs(&root_two, &specs, &src, &[mode_flag]);
        assert_eq!(code, 0, "{mode_name} two-dbs: stdout={stdout}\nstderr={stderr}");
        let summary = json::parse(&fs::read(root_two.join("summary.json")).unwrap()).unwrap();
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");

        // 3. Duplicate commands for one file (two distinct command flags on a1.cpp).
        let root_dup = test_root(&format!("complete-dup-{mode_name}"));
        let (src_d, _) = write_four_unit_fixture(&root_dup);
        let ds = src_d.to_string_lossy();
        let a1 = format!("{ds}/a/a1.cpp");
        let a2 = format!("{ds}/a/a2.cpp");
        let dup_db = root_dup.join("dup.json");
        fs::write(
            &dup_db,
            format!(
                "[\n\
                  {{\"directory\": \"{ds}\", \"file\": \"{a1}\", \"arguments\": [\"{cc}\", \"-std=c++23\", \"-DM1=1\", \"-I{ds}\", \"-c\", \"{a1}\"]}},\n\
                  {{\"directory\": \"{ds}\", \"file\": \"{a1}\", \"arguments\": [\"{cc}\", \"-std=c++23\", \"-DM2=1\", \"-I{ds}\", \"-c\", \"{a1}\"]}},\n\
                  {{\"directory\": \"{ds}\", \"file\": \"{a2}\", \"arguments\": [\"{cc}\", \"-std=c++23\", \"-I{ds}\", \"-c\", \"{a2}\"]}}\n\
                ]\n"
            ),
        )
        .unwrap();
        let (code, stdout, stderr) =
            run_migrate(&root_dup, &[&dup_db], &src_d.join("a"), &[mode_flag, "--only", "a/"]);
        assert_eq!(code, 0, "{mode_name} dup: stdout={stdout}\nstderr={stderr}");
        let summary = json::parse(&fs::read(root_dup.join("summary.json")).unwrap()).unwrap();
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    }
}

/// Pinned known behavior of the old ordinary loop (without `--judged-control`
/// or `--site-ladders`): `--owned src/a --only a/` publishes even though
/// `src/b/b.cpp` is not selected, while `--owned src --only a/` keeps refusing
/// with `closure_gap` (exit 2).
#[test]
fn known_ordinary_mode_publishes_with_partial_selection_and_closure_gap_stays() {
    let root_ord = test_root("partial-ordinary-known");
    let (src, db) = write_four_unit_fixture(&root_ord);
    let (code, stdout, stderr) = run_migrate(&root_ord, &[&db], &src.join("a"), &["--only", "a/"]);
    assert_eq!(code, 0, "ordinary: stdout={stdout}\nstderr={stderr}");
    let summary = json::parse(&fs::read(root_ord.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(!fs::read_to_string(root_ord.join("final.patch")).unwrap().is_empty());

    let root_cg = test_root("partial-ordinary-closure-gap");
    let (src_cg, db_cg) = write_four_unit_fixture(&root_cg);
    let (code, stdout, stderr) = run_migrate(&root_cg, &[&db_cg], &src_cg, &["--only", "a/"]);
    assert_eq!(code, 2, "closure_gap: stdout={stdout}\nstderr={stderr}");
    assert!(stderr.contains("closure_gap: 2 owned file(s) read by no unit of the run"), "{stderr}");
}

/// Pin the exact refusal reason, the way out, `first` ordered by path (even
/// when the plan's size order puts another file first), and the summary's
/// identity fields (`from`, `to`, `closed_world`).
#[test]
fn the_refusal_says_why_and_names_the_way_out() {
    for mode in ["--judged-control", "--site-ladders"] {
        let root = test_root("partial-message");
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

/// A refused partial selection overwrites any previous `--patch` with empty
/// bytes and removes any previous `--vfs` and `--declared`, so the outputs
/// never disagree with the new `overlay: null` summary.
#[test]
fn refused_partial_selection_clears_previous_patch_and_vfs() {
    for (mode_name, mode_flag) in [("engine", "--judged-control"), ("ladders", "--site-ladders")] {
        let root = test_root(&format!("partial-clears-outputs-{mode_name}"));
        let (src, db) = write_four_unit_fixture(&root);
        let decl = root.join("decl");
        let decl_s = decl.to_string_lossy().into_owned();
        let (code1, out1, err1) =
            run_migrate(&root, &[&db], &src, &[mode_flag, "--declared", &decl_s]);
        assert_eq!(code1, 0, "{mode_name} whole run: {out1}\n{err1}");
        assert!(!fs::read_to_string(root.join("final.patch")).unwrap().is_empty());
        assert!(root.join("vfs.json").is_file());
        assert!(decl.is_file(), "{mode_name}: whole run must write declared container");

        let (code2, _, err2) = run_migrate(
            &root,
            &[&db],
            &src.join("a"),
            &[mode_flag, "--only", "a/", "--declared", &decl_s],
        );
        assert_eq!(code2, 2, "{mode_name} partial run: {err2}");
        assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap(), "");
        assert!(!root.join("vfs.json").exists(), "{mode_name}: old vfs.json must be removed");
        assert!(!decl.exists(), "{mode_name}: old declared container must be removed");
        let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
        assert_eq!(get_str(&summary, "stop_reason"), Some("incomplete_verification"));
        assert_eq!(summary.get("overlay"), Some(&Value::Null));
    }
}
