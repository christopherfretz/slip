//! `spec/migrate.md` §9.2. The placement allowlist closes over the database, including commands that
//! never see the edited file. A waived conditional arm must also close across all readers.
use std::path::Path;

use slip_model::Shard;

use super::{
    Access, BasisRoot, Digest, ORDINARY, Phase, Store, Value, fs, get_field, get_str, json,
    one_pass, oracle, os, run_slip_env, test_root,
};

/// The one pass with the images judged by the commands' compiler: the outcome digest
/// decides nothing while a unit stays in an unnamed namespace.
const COMPILED: [&str; 1] = ["--judged-control"];

fn write_macro_headers(src: &Path) {
    // The same literal include is live in one entry and skipped in another.
    // Its resolved target was already read, so it needs no A6 waiver.
    fs::write(
        src.join("repeat.h"),
        "#ifdef WP217_READ_ON_REPEAT\n#include \"neutral.h\"\n#endif\n",
    )
    .unwrap();
    fs::write(src.join("neutral.h"), "#define WP217_UNUSED 1\n").unwrap();
    fs::write(src.join("external-config.h"), "#undef UINT64_MAX\n#define UINT64_MAX namespace\n")
        .unwrap();
}

#[test]
fn placement_a5_requires_neutrality_in_every_command() {
    let root = test_root("placement-a5");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let source = src.join("edit.cpp");
    let other = src.join("other.cpp");
    let excluded = root.join("reader.S");
    fs::write(&excluded, "#ifdef UINT64_MAX\n#endif\n").unwrap();
    let policy = root.join("policy");
    let db = root.join("compile_commands.json");
    fs::write(
        &source,
        "#ifndef UINT64_MAX\n#define UINT64_MAX 0xffffffffffffffffULL\n#endif\n\
         unsigned long long capacity = UINT64_MAX;\n\
         namespace legacy {\nint move() { return 1; }\nnamespace {\n\
         int stay() { return 2; }\nint other() { return 3; }\n}\n}\n\
         int main() { return legacy::move() + legacy::stay() + legacy::other() - 6; }\n",
    )
    .unwrap();
    fs::write(
        &other,
        "#define WP217_READ_ON_REPEAT\n#include \"repeat.h\"\n#undef WP217_READ_ON_REPEAT\n\
         #include \"repeat.h\"\n\
         #ifdef WP217_READ_CONFIG\n#include \"external-config.h\"\n#endif\nint unrelated();\n",
    )
    .unwrap();
    write_macro_headers(&src);
    fs::write(&policy, "stay legacy::(anonymous namespace)::stay()\n").unwrap();

    for (label, closed, requested, only, definition, expected) in [
        ("allowed", true, true, false, "-DUINT64_MAX=99", true),
        ("excluded-test", true, true, false, "-DUINT64_MAX=99", false),
        ("foreign-definition", true, true, false, "-DUINT64_MAX=namespace", false),
        ("active-include", true, true, false, "-DUINT64_MAX=99", false),
        ("open", false, true, false, "-DUINT64_MAX=99", false),
        ("partial", true, true, true, "-DUINT64_MAX=99", false),
        ("default-off", true, false, false, "-DUINT64_MAX=99", false),
    ] {
        let commands =
            [(source.as_path(), None), (other.as_path(), Some(definition))].into_iter().chain(
                (label == "active-include")
                    .then_some((other.as_path(), Some("-DWP217_READ_CONFIG"))),
            );
        let commands =
            commands.chain((label == "excluded-test").then_some((excluded.as_path(), None)));
        write_commands(&src, &db, commands);

        let store = root.join(format!("{label}-store"));
        let summary = root.join(format!("{label}-summary.json"));
        let patch = root.join(format!("{label}.patch"));
        let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
        let owned = if only { source.as_path() } else { src.as_path() };
        for (flag, path) in [
            ("--db", db.as_path()),
            ("--owned", owned),
            ("--policy", policy.as_path()),
            ("--store", store.as_path()),
            ("--summary", summary.as_path()),
            ("--patch", patch.as_path()),
        ] {
            args.extend([flag.into(), path.as_os_str().to_owned()]);
        }
        if closed {
            args.push("--closed-world".into());
        }
        if requested {
            args.push("--placement-assumptions".into());
        }
        if only {
            args.extend(os(&["--only", "edit.cpp"]));
        }
        args.extend(one_pass(&COMPILED));
        let (status, stdout, stderr) = run_slip_env(&args, Some("1"));
        // A run of some of the units is no whole verification: it publishes nothing.
        assert_eq!(status, i32::from(only), "{label}: {stdout}\n{stderr}");
        let report = json::parse(&fs::read(summary).unwrap()).unwrap();
        if only {
            assert_eq!(get_str(&report, "stop_reason"), Some("incomplete_verification"));
        }
        let assumptions = get_field(&report, "assumptions").unwrap();
        let a5 = get_field(assumptions, "a5").unwrap();
        assert_eq!(get_field(a5, "enabled"), Some(&Value::Bool(closed && requested && !only)));
        let Some(Value::Array(allowed)) = get_field(a5, "allowed") else {
            panic!("{label}: {a5:?}");
        };
        let name = Value::Str("UINT64_MAX".to_owned());
        assert_eq!(allowed.contains(&name), expected, "{label}: {a5:?}");
        if label == "excluded-test" {
            assert!(stdout.contains("macro=UINT64_MAX@"), "{stdout}");
        }
        if matches!(label, "foreign-definition" | "active-include") {
            assert_refused_as_non_neutral(a5);
        }
        assert_skipped_include_waivers(assumptions, label, expected);
        // `edit.cpp` is the only command that reads its cuts, so Kiln's
        // observed-unit scope (A8) closes them on that command alone, A5
        // refusal or not: the non-neutral definitions are other commands'.
        let observed = closed && requested && !only;
        let patch = fs::read_to_string(patch).unwrap_or_default();
        assert_eq!(patch.contains("acme::move()"), expected || observed, "{label}: {patch}");
        // The anonymous run requires a second certificate from RequalSession.
        assert_eq!(
            patch.contains("namespace legacy { namespace {"),
            expected || observed,
            "{label}: {patch}"
        );
    }
}

fn assert_refused_as_non_neutral(a5: &Value) {
    let Some(Value::Array(refused)) = get_field(a5, "refused") else {
        panic!("{a5:?}");
    };
    assert!(refused.iter().any(|row| get_str(row, "name") == Some("UINT64_MAX")
        && get_str(row, "reason").unwrap().starts_with("non-neutral:")));
}

fn assert_skipped_include_waivers(assumptions: &Value, label: &str, expected: bool) {
    let a6 = get_field(assumptions, "a6").unwrap();
    let waivers = get_field(a6, "macro_neutrality").unwrap().as_array().unwrap();
    let waived_include = waivers.iter().any(|row| {
        get_str(row, "name") == Some("UINT64_MAX")
            && get_field(row, "waived_sites").unwrap().as_array().unwrap().iter().any(|site| {
                get_str(site, "kind") == Some("skipped_include")
                    && get_str(site, "file").is_some_and(|file| file.ends_with("other.cpp"))
                    && get_str(site, "condition_text")
                        .is_some_and(|text| text.contains("external-config.h"))
                    && get_str(site, "observer").is_some()
            })
    });
    assert_eq!(waived_include, expected, "{label}: {a6:?}");
    assert!(
        waivers.iter().all(|row| {
            get_field(row, "waived_sites").unwrap().as_array().unwrap().iter().all(|site| {
                get_str(site, "condition_text").is_none_or(|text| !text.contains("neutral.h"))
            })
        }),
        "{label}: the reread does not need an include waiver: {a6:?}",
    );
}

#[test]
fn placement_a6_refuses_an_arm_read_by_a_command_that_refuses_the_cut() {
    assert_a6_arm_closure(true, true, false, "");
}

#[test]
fn placement_a6_closes_an_arm_read_by_no_command() {
    assert_a6_arm_closure(false, true, true, "");
    assert_a6_arm_closure(false, false, false, "");
}

#[test]
fn placement_a6_rechecks_the_qualified_member_facts() {
    // Unlike an ordinary member cut, the envelope around a conditional is itself
    // a survey fact. The closed A6 waiver exposes that envelope to the fold.
    let conditional = "#if 1\ninline int together() { return 4; }\n\
        inline int guarded() { return 5; }\n#endif\ninline int later_hold() { return 6; }\n";
    assert_a6_arm_closure(false, true, true, conditional);
}

/// Both commands read the same header and cut. The active command executes the
/// scope-changing macro redefinition, which Kiln refuses even with A6 enabled.
fn assert_a6_arm_closure(
    second_reads_arm: bool,
    opt_in: bool,
    expected_move: bool,
    conditional: &str,
) {
    let root = test_root("placement-a6");
    let header = root.join("placement.h");
    let first = root.join("first.cpp");
    let second = root.join("second.cpp");
    let policy = root.join("policy");
    let db = root.join("compile_commands.json");
    let store = root.join("store");
    let summary = root.join("summary.json");
    let patch = root.join("change.patch");
    let vfs = root.join("vfs.json");
    let arm = "#ifdef A6_SCOPE";
    fs::write(
        &header,
        format!(
            "{arm}\n#define WRAP namespace hidden {{\nWRAP\n#undef WRAP\n#define WRAP }}\nWRAP\n#endif\n\
             namespace legacy {{\ninline int move() {{ return 1; }}\n{conditional}namespace {{\n\
             int stay() {{ return 2; }}\nint other() {{ return 3; }}\n}}\n}}\n"
        ),
    )
    .unwrap();
    for (name, source) in [("first", &first), ("second", &second)] {
        fs::write(
            source,
            format!(
                "#include \"placement.h\"\nint {name}() {{ return legacy::move() + legacy::stay() + legacy::other(); }}\n"
            ),
        )
        .unwrap();
    }
    let mut stays = "stay legacy::(anonymous namespace)::stay()\n".to_owned();
    if !conditional.is_empty() {
        stays.push_str("stay legacy::guarded()\nstay legacy::later_hold()\n");
    }
    fs::write(&policy, stays).unwrap();

    let second_flag = if second_reads_arm { "-DA6_SCOPE" } else { "-UA6_SCOPE" };
    let configurations = [(&first, "-UA6_SCOPE"), (&second, second_flag)];
    write_commands(&root, &db, configurations.map(|(file, flag)| (file.as_path(), Some(flag))));

    let mut args =
        os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1", "--closed-world"]);
    for (flag, path) in [
        ("--db", db.as_path()),
        ("--owned", root.as_ref()),
        ("--policy", policy.as_path()),
        ("--store", store.as_path()),
        ("--summary", summary.as_path()),
        ("--patch", patch.as_path()),
        ("--vfs", vfs.as_path()),
    ] {
        args.extend([flag.into(), path.as_os_str().to_owned()]);
    }
    if opt_in {
        args.push("--placement-assumptions".into());
    }
    // The wrap whose member facts are rechecked closes in a second round only.
    let pass = if conditional.is_empty() { COMPILED[0] } else { ORDINARY };
    args.extend(one_pass(&[pass]));
    let (status, stdout, stderr) = run_slip_env(&args, Some("1"));
    assert_eq!(status, 0, "{stdout}\n{stderr}");
    let report = json::parse(&fs::read(summary).unwrap()).unwrap();
    let a6 = get_field(get_field(&report, "assumptions").unwrap(), "a6").unwrap();
    let has_arm = |decisions| {
        let Some(Value::Array(rows)) = get_field(a6, decisions) else { panic!("{a6:?}") };
        rows.iter().any(|row| {
            get_str(row, "file").is_some_and(|file| file.ends_with("placement.h"))
                && get_str(row, "condition_text") == Some(arm)
        })
    };
    assert_eq!(has_arm("closed"), opt_in && !second_reads_arm, "{a6:?}");
    assert_eq!(has_arm("refused"), opt_in && second_reads_arm, "{a6:?}");

    let assumptions = get_field(&report, "rounds").unwrap().as_array().unwrap();
    let used = assumptions.iter().any(|round| {
        get_field(round, "placement_assumptions")
            .is_some_and(|used| get_field(used, "A6-observed-configurations").is_some())
    });
    assert_eq!(used, expected_move, "{assumptions:?}");
    if !conditional.is_empty() {
        assert_same_qualified_facts(&store, &report);
    }

    // A command that takes the scope-changing arm refuses the cuts on A6,
    // but both commands admit them on A8 with one witness (the arm opens and
    // closes `hidden` before `legacy`), so the database closes the wrap.
    let moves = expected_move || (opt_in && second_reads_arm);
    let patch = fs::read_to_string(patch).unwrap_or_default();
    assert_eq!(patch.contains("+namespace acme {"), moves, "{patch}");
    assert_eq!(patch.matches("acme::move()").count(), if moves { 2 } else { 0 }, "{patch}");
    for (file, flag) in configurations {
        let out = oracle::oracle()
            .compile()
            .args(["-std=c++17", "-fsyntax-only", flag, "-ivfsoverlay"])
            .arg(&vfs)
            .arg(file)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}: {}",
            file.display(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

fn write_commands<'a>(
    root: &Path,
    db: &Path,
    configurations: impl IntoIterator<Item = (&'a Path, Option<&'a str>)>,
) {
    let compiler = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let commands = configurations.into_iter().map(|(file, flag)| {
        let file = file.to_string_lossy().into_owned();
        let arguments = [compiler.clone(), "-std=c++17".to_owned(), "-c".to_owned()]
            .into_iter()
            .chain(flag.map(str::to_owned))
            .chain([file.clone()])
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

fn assert_same_qualified_facts(store: &Path, report: &Value) {
    let plan = Digest::from_hex(get_str(report, "plan").unwrap()).unwrap();
    let basis = BasisRoot::from_bytes(&fs::read(store.join("basis.1")).unwrap()).unwrap();
    let store = Store::open(store, Access::Shared).unwrap();
    assert_eq!(basis.observers.len(), 2);
    for observer in basis.observers {
        let facts = |round| {
            let bytes = store.read_shard(&plan, Phase::Map, round, &observer).unwrap().unwrap();
            Shard::from_bytes(&bytes).unwrap().facts.unwrap()
        };
        let qualified = facts(1 << 61);
        assert_ne!(facts(0), qualified, "the member envelope needs a closed assumption");
        assert_eq!(facts(1), qualified, "every member fact must recheck byte for byte");
    }
    let rounds = get_field(report, "rounds").unwrap().as_array().unwrap();
    assert!(
        rounds.iter().all(|round| get_field(round, "basis_verified") == Some(&Value::Bool(true)))
    );
}

#[test]
fn placement_a6_rediscovery_closes_the_fallback_after_a5_is_checked() {
    check_rediscovered_arm(false);
}

#[test]
fn placement_a6_rediscovery_rejects_the_fallback_read_by_another_command() {
    check_rediscovered_arm(true);
}

/// `DiscoverAll` admits `WP217_FALLBACK` through A5, without waiving `#else`.
/// A third command defines `WP217_FALLBACK` non-neutrally, so A5 refuses it and
/// rediscovery runs with only `WP217_SEED` allowed, where Kiln instead waives
/// the inactive `#else`. The second command reads `fallback.h` *after* its own
/// cut, so it cannot supply a placement answer for `edit.cpp` but can still
/// veto the rediscovered arm.
fn check_rediscovered_arm(active: bool) {
    let root = test_root("placement-a6-rediscovery");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let edit = src.join("edit.cpp");
    let other = src.join("other.cpp");
    let non_neutral = src.join("non_neutral.cpp");
    fs::write(
        src.join("fallback.h"),
        "#ifndef WP217_FALLBACK\n#define WP217_FALLBACK 10\n#endif\n\
         static int fallback() {\n#ifndef LIVE\n  return 1;\n#else\n  return WP217_FALLBACK;\n\
         #endif\n}\n",
    )
    .unwrap();
    fs::write(
        &edit,
        "#include \"fallback.h\"\nnamespace legacy {\nint move() { return 1; }\n\
         int stay() { return 2; }\n}\nint main() { return legacy::move() + legacy::stay() - 3; }\n",
    )
    .unwrap();
    // Ensure a nonempty A5 allowlist AND an independently closed A6 cut.
    // The old checked pass therefore asked Kiln with A6 enabled, but
    // rejected the new arm because its receipt covered only WP217_SCOPE.
    fs::write(
        &other,
        "#ifndef WP217_SEED\n#define WP217_SEED 11\n#endif\nint count = WP217_SEED;\n\
         #ifdef WP217_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n\
         #define WRAP }\nWRAP\n#endif\nnamespace legacy {\nint seed() { return 4; }\n\
         int fixed() { return 5; }\n}\n#include \"fallback.h\"\n\
         int other() { return legacy::seed() + legacy::fixed(); }\n",
    )
    .unwrap();
    fs::write(&non_neutral, "int unrelated() { return 0; }\n").unwrap();
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::stay()\nstay legacy::fixed()\n").unwrap();
    let db = root.join("compile_commands.json");
    let flag = if active { "-DLIVE" } else { "-ULIVE" };
    write_commands(
        &src,
        &db,
        [
            (edit.as_path(), None),
            (other.as_path(), Some(flag)),
            (non_neutral.as_path(), Some("-DWP217_FALLBACK=namespace")),
        ],
    );

    let summary = root.join("summary.json");
    let patch = root.join("change.patch");
    let vfs = root.join("vfs.json");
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
        ("--db", &db),
        ("--owned", &src),
        ("--policy", &policy),
        ("--store", &root.join("store")),
        ("--summary", &summary),
        ("--patch", &patch),
        ("--vfs", &vfs),
    ] {
        args.extend([name.into(), path.as_os_str().to_owned()]);
    }
    args.extend(one_pass(&COMPILED));
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let report = json::parse(&fs::read(summary).unwrap()).unwrap();
    assert_eq!(get_str(&report, "plan_state"), Some("declared_partial"));
    assert_rediscovery_receipts(&report, active);
    // `other.cpp` vetoes the A6 arm, but it never reads `edit.cpp`: on A8
    // only `edit.cpp` carries the obligation for its cuts, so they move
    // either way, without a pin.
    assert_eq!(super::get_u64(&report, "pins_added"), Some(0));

    let patch = fs::read_to_string(patch).unwrap();
    assert!(patch.contains("acme::seed() + legacy::fixed()"), "{patch}");
    assert!(patch.contains("acme::move() + legacy::stay()"), "{patch}");
    assert_eq!(super::clang_runs_fixture(&edit, &root.join("post"), Some(&vfs)), 0);
    let result = oracle::oracle()
        .compile()
        .args(["-std=c++17", "-fsyntax-only", flag, "-ivfsoverlay"])
        .arg(&vfs)
        .arg(&other)
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
}

fn assert_rediscovery_receipts(report: &Value, active: bool) {
    let assumptions = get_field(report, "assumptions").unwrap();
    let a5 = get_field(assumptions, "a5").unwrap();
    assert_eq!(
        get_field(a5, "allowed").unwrap().as_array().unwrap(),
        &[Value::Str("WP217_SEED".into())]
    );
    assert!(
        get_field(a5, "refused").unwrap().as_array().unwrap().iter().any(|row| get_str(
            row, "name"
        ) == Some(
            "WP217_FALLBACK"
        )),
        "{a5:?}"
    );
    let a6 = get_field(assumptions, "a6").unwrap();
    let closed = get_field(a6, "closed").unwrap().as_array().unwrap();
    assert!(closed.iter().any(|row| get_str(row, "condition_text") == Some("#ifdef WP217_SCOPE")));
    let fallback = |row: &Value| {
        get_str(row, "file").is_some_and(|file| file.ends_with("fallback.h"))
            && get_str(row, "condition_text") == Some("#else")
    };
    assert_eq!(closed.iter().any(fallback), !active, "{a6:?}");
    let refused = get_field(a6, "refused").unwrap().as_array().unwrap();
    let blocker = refused.iter().find(|row| fallback(row));
    assert_eq!(blocker.is_some(), active, "{a6:?}");
    if let Some(blocker) = blocker {
        let units = get_field(report, "units").unwrap().as_array().unwrap();
        let other = units
            .iter()
            .find(|unit| get_str(unit, "main_path").is_some_and(|file| file.ends_with("other.cpp")))
            .unwrap();
        assert_eq!(get_str(blocker, "observer").unwrap(), get_str(other, "observer").unwrap());
    }
}

/// F1: prove A5 allowlists reach every `RequalSession` constructor in
/// `retained.rs`:
/// - (a) `check_root_cut` (`with_split_segments_options` on a macro-opened split)
/// - (b) `session()` split branch (`with_split_segments_options` with an added
///   `using namespace` pair on a wrapped opening)
/// - (c) `session()` retained-openings branch (`with_retained_openings_options`
///   with an added `using namespace` pair when openings are unsplit)
#[test]
fn placement_a5_reaches_all_requal_session_constructors() {
    let prelude = "#ifndef UINT64_MAX\n#define UINT64_MAX 0xffffffffffffffffULL\n#endif\n\
                   unsigned long long capacity = UINT64_MAX;\n";
    let cases = [
        (
            "check-root-cut",
            format!(
                "{prelude}#define OPEN_LEGACY namespace legacy {{\n#define CLOSE_LEGACY }}\n\
                 OPEN_LEGACY\nint stay() {{ return 2; }}\nint move() {{ return 1; }}\nCLOSE_LEGACY\n\
                 int main() {{ return legacy::move() + legacy::stay() - 3; }}\n"
            ),
            "acme::move()",
        ),
        (
            "session-split-segments",
            format!(
                "{prelude}namespace legacy {{\nnamespace sys {{\nvoid run();\n\
                 int moving() {{ return 1; }}\n}}\n}}\nusing namespace legacy;\n\
                 void sys::run() {{}}\n\
                 int main() {{ sys::run(); return legacy::sys::moving() - 1; }}\n"
            ),
            "void ::legacy::sys::run()",
        ),
        (
            "session-retained-openings",
            format!(
                "{prelude}namespace legacy {{ namespace sys {{ void run(); }} }}\n\
                 namespace legacy {{ namespace sys {{ int moving() {{ return 1; }} }} }}\n\
                 using namespace legacy;\n\
                 void sys::run() {{}}\n\
                 int main() {{ sys::run(); return legacy::sys::moving() - 1; }}\n"
            ),
            "void ::legacy::sys::run()",
        ),
    ];

    for (label, code, expected_edit) in cases {
        let root = test_root(&format!("wp217-f1-{label}"));
        let source = root.join("edit.cpp");
        let policy = root.join("policy");
        let db = root.join("compile_commands.json");
        let summary = root.join("summary.json");
        let patch = root.join("change.patch");
        let vfs = root.join("vfs.json");
        fs::write(&source, &code).unwrap();
        let stay_name = if label == "check-root-cut" {
            "stay legacy::stay()\n"
        } else {
            "stay legacy::sys::run\n"
        };
        fs::write(&policy, stay_name).unwrap();
        write_commands(&root, &db, [(source.as_path(), None)]);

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
        for (flag, path) in [
            ("--db", db.as_path()),
            ("--owned", root.as_ref()),
            ("--policy", policy.as_path()),
            ("--store", &root.join("store")),
            ("--summary", summary.as_path()),
            ("--patch", patch.as_path()),
            ("--vfs", vfs.as_path()),
        ] {
            args.extend([flag.into(), path.as_os_str().to_owned()]);
        }
        args.extend(one_pass(&COMPILED));
        let (status, stdout, stderr) = run_slip_env(&args, Some("1"));
        assert_eq!(status, 0, "{label}: {stdout}\n{stderr}");
        let report = json::parse(&fs::read(&summary).unwrap()).unwrap();
        assert_eq!(get_str(&report, "plan_state"), Some("declared_partial"), "{label}: {report:?}");
        let a5 = get_field(get_field(&report, "assumptions").unwrap(), "a5").unwrap();
        let allowed = get_field(a5, "allowed").unwrap().as_array().unwrap();
        assert!(
            allowed.contains(&Value::Str("UINT64_MAX".to_owned())),
            "{label}: expected UINT64_MAX allowed: {a5:?}"
        );
        let patch_text = fs::read_to_string(&patch).unwrap_or_default();
        assert!(
            patch_text.contains(expected_edit),
            "{label}: expected `{expected_edit}` in patch:\n{patch_text}"
        );
        assert_eq!(super::clang_runs_fixture(&source, &root.join("post"), Some(&vfs)), 0);
    }
}

/// F11: pin the `ev.unknown != 0` rediscovery trigger in `Report::prepare`.
///
/// At Kiln `833461032d` (WP-5392), `DiscoverAll + A6` already yields to any
/// exact A6 alternative on a single hazard, so `AssumedExternalMacros::Unknown`
/// only survives discovery when a hazard has no exact A6 fallback. When the
/// same cut also carries an exact A6 arm (`#ifdef WP217_SCOPE`), discovery
/// records both `ev.unknown > 0` and that provisional arm (with `a5.names`
/// empty and `a5.refused` empty, so `!ev.names.is_subset(&names)` is false).
/// Rediscovery under the frozen allowlist must re-run for `edit.cpp` and
/// replace its provisional answer with Kiln's refusal so `close_arms` does not
/// falsely close `#ifdef WP217_SCOPE` for an uncertified cut.
#[test]
fn placement_a6_rediscovery_replaces_unknown_a5_provisional_arm() {
    let root = test_root("wp217-f11-unknown-rediscovery");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let edit = src.join("edit.cpp");
    let other = src.join("other.cpp");
    fs::write(
        &edit,
        "inline int plain_func() { return 1; }\n\
         #ifndef WP217_ALIAS\n\
         #define WP217_ALIAS plain_func\n\
         #endif\n\
         inline int use_alias() { return WP217_ALIAS(); }\n\
         #ifdef WP217_SCOPE\n\
         #define WRAP namespace hidden {\n\
         WRAP\n\
         #undef WRAP\n\
         #define WRAP }\n\
         WRAP\n\
         #endif\n\
         namespace legacy {\n\
         int move() { return 1; }\n\
         int stay() { return 2; }\n\
         }\n\
         int main() { return legacy::move() + legacy::stay() + use_alias() - 4; }\n",
    )
    .unwrap();
    fs::write(&other, "int unrelated() { return 0; }\n").unwrap();
    let policy = root.join("policy");
    fs::write(&policy, "stay legacy::stay()\n").unwrap();
    let db = root.join("compile_commands.json");
    write_commands(
        &src,
        &db,
        [(edit.as_path(), Some("-DWP217_ALIAS=plain_func")), (other.as_path(), None)],
    );

    let summary = root.join("summary.json");
    let patch = root.join("change.patch");
    let vfs = root.join("vfs.json");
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
        ("--db", &db),
        ("--owned", &src),
        ("--policy", &policy),
        ("--store", &root.join("store")),
        ("--summary", &summary),
        ("--patch", &patch),
        ("--vfs", &vfs),
    ] {
        args.extend([name.into(), path.as_os_str().to_owned()]);
    }
    args.extend(one_pass(&COMPILED));
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let report = json::parse(&fs::read(&summary).unwrap()).unwrap();
    let assumptions = get_field(&report, "assumptions").unwrap();
    let a5 = get_field(assumptions, "a5").unwrap();
    assert!(
        super::get_u64(a5, "unknown_dependencies").unwrap_or(0) > 0,
        "expected DiscoverAll Unknown A5 dependency: {a5:?}"
    );
    assert!(
        get_field(a5, "allowed").unwrap().as_array().unwrap().is_empty(),
        "expected no allowed A5 names so only ev.unknown != 0 triggers rediscovery: {a5:?}"
    );
    assert!(
        get_field(a5, "refused").unwrap().as_array().unwrap().is_empty(),
        "expected no refused A5 names so !ev.names.is_subset(&names) is false: {a5:?}"
    );
    let a6 = get_field(assumptions, "a6").unwrap();
    assert!(
        get_field(a6, "closed").unwrap().as_array().unwrap().is_empty(),
        "rediscovery must drop provisional A6 arm on Unknown-A5 refused cut: {a6:?}"
    );
    assert_eq!(super::get_u64(a6, "closed_cuts"), Some(0), "{a6:?}");
    assert_eq!(super::get_u64(a6, "waived_arms"), Some(0), "{a6:?}");
    // The cut that rediscovery refuses on A5 and A6 is read by `edit.cpp`
    // alone, which admits it on A8: it moves without a pin.
    assert_eq!(super::get_u64(&report, "pins_added"), Some(0), "{report:?}");
    let patch = fs::read_to_string(&patch).unwrap();
    assert!(patch.contains("acme::move() + legacy::stay()"), "{patch}");
    assert_eq!(super::clang_runs_fixture(&edit, &root.join("post"), Some(&vfs)), 0);
}

/// `round` names an opening in `file` that is not cut because its stays cannot be
/// honoured there.
fn refused_opening(round: &Value, file: &str) -> bool {
    let sites = get_field(round, "site_ladders").and_then(|ladders| get_field(ladders, "sites"));
    sites.and_then(Value::as_array).unwrap().iter().any(|site| {
        get_str(site, "path").unwrap().ends_with(file)
            && get_field(site, "classes").unwrap().as_array().unwrap()
                == [Value::Str("stay_not_honoured".to_owned())]
    })
}

/// WP-481: placement assumptions are never dropped silently.
/// Two-unit fixture with a macro-defined namespace guarded by `#ifdef A6_SCOPE`
/// whose placement is refused without A6 and edited with it, under closed world
/// and `--placement-assumptions`:
/// (a) alone -> enabled, edited, both units accepted, `assumptions=on`, no stderr notice;
/// (b) plus one incomplete `.S` entry -> disabled, stderr & `summary.json` name the `.S` entry
///     and `unsupported_language: .S`, `assumptions=off(1 excluded, 0 unselected, 0 failed)`,
///     wrong 0, refused site reported with its real cause;
/// (c) plus an unparsable `.cpp` entry -> disabled, named as `round0_failed`;
/// (d) `--only` leaving an observer unselected -> disabled, named as `unselected`;
/// (e) assumptions not requested -> no stderr diagnostic and no `assumptions=` tag.
#[test]
#[allow(clippy::too_many_lines, reason = "runs all five WP-481 fixture subcases (a)-(e)")]
fn wp481_placement_assumptions_never_dropped_silently() {
    let root = test_root("wp481-assumptions");
    let src = root.join("src");
    let extra = root.join("extra");
    fs::create_dir(&src).unwrap();
    fs::create_dir(&extra).unwrap();
    let header = src.join("ns_macro.h");
    let first = src.join("first.cpp");
    let second = src.join("second.cpp");
    let asm_file = extra.join("fast_asm.S");
    let broken_cpp = extra.join("broken.cpp");
    let policy = root.join("policy");
    let db = root.join("compile_commands.json");

    fs::write(
        &header,
        "#ifdef A6_SCOPE\n\
         #define WRAP namespace hidden {\n\
         WRAP\n\
         #undef WRAP\n\
         #define WRAP }\n\
         WRAP\n\
         #endif\n\
         namespace legacy {\n\
         inline int move() { return 1; }\n\
         namespace {\n\
         int stay() { return 2; }\n\
         int other() { return 3; }\n\
         }\n\
         }\n",
    )
    .unwrap();
    for (name, path) in [("first", &first), ("second", &second)] {
        fs::write(
            path,
            format!(
                "#include \"ns_macro.h\"\n\
                 int {name}() {{ return legacy::move() + legacy::stay() + legacy::other(); }}\n"
            ),
        )
        .unwrap();
    }
    fs::write(&asm_file, "#error incomplete record\n.text\n.globl asm_stub\nasm_stub:\n  ret\n")
        .unwrap();
    fs::write(&broken_cpp, "this is not valid C++ @@@;\n").unwrap();
    fs::write(&policy, "stay legacy::(anonymous namespace)::stay()\n").unwrap();

    let compiler = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let write_db = |entries: Vec<(&Path, Vec<&str>)>| {
        let rows: Vec<Value> = entries
            .into_iter()
            .map(|(file, extra)| {
                let mut argv = vec![Value::Str(compiler.clone())];
                for f in extra {
                    argv.push(Value::Str(f.to_owned()));
                }
                argv.extend([Value::Str("-c".to_owned()), Value::Str(file.display().to_string())]);
                Value::Object(vec![
                    ("directory".to_owned(), Value::Str(src.display().to_string())),
                    ("file".to_owned(), Value::Str(file.display().to_string())),
                    ("arguments".to_owned(), Value::Array(argv)),
                ])
            })
            .collect();
        fs::write(&db, json::write_pretty(&Value::Array(rows)).unwrap()).unwrap();
    };
    let check_post = |unit: &Path, vfs: &Path| {
        let out = oracle::oracle()
            .compile()
            .args(["-std=c++20", "-fsyntax-only", "-UA6_SCOPE", "-ivfsoverlay"])
            .arg(vfs)
            .arg(unit)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "post-image must compile cleanly for {}: {}",
            unit.display(),
            String::from_utf8_lossy(&out.stderr)
        );
    };

    let run_by = |search: &[&str],
                  label: &str,
                  requested: bool,
                  only: Option<&str>,
                  expect_code: i32,
                  entries: Vec<(&Path, Vec<&str>)>| {
        write_db(entries);
        let store = root.join(format!("{label}-store"));
        let summary = root.join(format!("{label}-summary.json"));
        let patch = root.join(format!("{label}.patch"));
        let vfs = root.join(format!("{label}-vfs.json"));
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
        ]);
        if only.is_none() {
            args.extend(["--owned".into(), src.as_os_str().to_owned()]);
        } else {
            args.extend(["--owned".into(), header.as_os_str().to_owned()]);
            args.extend(["--owned".into(), first.as_os_str().to_owned()]);
            args.extend(["--readonly".into(), second.as_os_str().to_owned()]);
        }
        for (flag, path) in [
            ("--db", db.as_path()),
            ("--policy", policy.as_path()),
            ("--store", store.as_path()),
            ("--summary", summary.as_path()),
            ("--patch", patch.as_path()),
            ("--vfs", vfs.as_path()),
        ] {
            args.extend([flag.into(), path.as_os_str().to_owned()]);
        }
        if requested {
            args.push("--placement-assumptions".into());
        }
        if let Some(sub) = only {
            args.extend(os(&["--only", sub]));
        }
        args.extend(one_pass(search));
        let (code, stdout, stderr) = run_slip_env(&args, Some("1"));
        assert_eq!(code, expect_code, "{label}: {stdout}\n{stderr}");
        let doc = json::parse(&fs::read(&summary).unwrap()).unwrap();
        let patch_text = fs::read_to_string(&patch).unwrap_or_default();
        (stdout, stderr, doc, patch_text, vfs)
    };
    let run_case = |label: &str, requested, only, code, entries| {
        run_by(&COMPILED, label, requested, only, code, entries)
    };

    let base_entries = || {
        vec![
            (first.as_path(), vec!["-std=c++20", "-UA6_SCOPE"]),
            (second.as_path(), vec!["-std=c++20", "-UA6_SCOPE"]),
        ]
    };

    // (a) Alone: assumptions enabled, site edited, both units accepted, no disabled stderr notice.
    let (out_a, err_a, doc_a, patch_a, vfs_a) = run_case("a-alone", true, None, 0, base_entries());
    assert!(out_a.contains("assumptions=on"), "{out_a}");
    assert!(!err_a.contains("placement assumptions requested but disabled"), "{err_a}");
    let asmp_a = get_field(&doc_a, "assumptions").unwrap();
    assert_eq!(get_field(asmp_a, "requested"), Some(&Value::Bool(true)));
    assert_eq!(get_field(asmp_a, "enabled"), Some(&Value::Bool(true)));
    assert_eq!(get_field(asmp_a, "disabled_by"), Some(&Value::Array(Vec::new())));
    assert!(patch_a.contains("acme::move()"), "expected A6-enabled edit:\n{patch_a}");
    for unit in [&first, &second] {
        check_post(unit, &vfs_a);
    }

    // (b) Plus one incomplete `.S` entry: disabled, stderr & summary.json name it, wrong 0.
    let mut entries_b = base_entries();
    entries_b.push((asm_file.as_path(), vec![]));
    let (out_b, err_b, doc_b, patch_b, vfs_b) = run_case("b-asm", true, None, 0, entries_b);
    assert!(out_b.contains("assumptions=off(1 excluded, 0 unselected, 0 failed)"), "{out_b}");
    assert!(
        err_b.contains("placement assumptions requested but disabled")
            && err_b.contains("fast_asm.S")
            && err_b.contains("not_a_compile:"),
        "stderr must name the excluded .S entry and reason:\n{err_b}"
    );
    let asmp_b = get_field(&doc_b, "assumptions").unwrap();
    assert_eq!(get_field(asmp_b, "requested"), Some(&Value::Bool(true)));
    assert_eq!(get_field(asmp_b, "enabled"), Some(&Value::Bool(false)));
    let disabled_b = get_field(asmp_b, "disabled_by").unwrap().as_array().unwrap();
    assert_eq!(disabled_b.len(), 1, "{disabled_b:?}");
    assert_eq!(get_str(&disabled_b[0], "kind"), Some("excluded"));
    assert!(get_str(&disabled_b[0], "path").unwrap().ends_with("fast_asm.S"));
    assert!(
        get_str(&disabled_b[0], "reason").is_some_and(|r| r.starts_with("not_a_compile:")),
        "{disabled_b:?}"
    );
    assert!(!patch_b.contains("acme::move()"), "without A6, site must stay refused:\n{patch_b}");
    // Still sound (wrong 0) and refused site reported with a real cause.
    for unit in [&first, &second] {
        check_post(unit, &vfs_b);
    }
    let rounds_b = get_field(&doc_b, "rounds").unwrap().as_array().unwrap();
    assert!(
        rounds_b.iter().any(|r| refused_opening(r, "/ns_macro.h")),
        "refused site must be reported with its real cause: {rounds_b:?}"
    );

    // (c) Plus an unparsable `.cpp` entry: disabled, named as round0_failed.
    let mut entries_c = base_entries();
    entries_c.push((broken_cpp.as_path(), vec!["-std=c++20"]));
    let (out_c, err_c, doc_c, _, _) =
        run_by(&["--site-ladders"], "c-broken", true, None, 1, entries_c.clone());
    assert!(out_c.contains("assumptions=off(0 excluded, 0 unselected, 1 failed)"), "{out_c}");
    assert!(
        err_c.contains("placement assumptions requested but disabled")
            && err_c.contains("broken.cpp")
            && err_c.contains("round0_failed"),
        "stderr must name the round-0 failure:\n{err_c}"
    );
    let disabled_c = get_field(get_field(&doc_c, "assumptions").unwrap(), "disabled_by")
        .unwrap()
        .as_array()
        .unwrap();
    assert_eq!(disabled_c.len(), 1, "{disabled_c:?}");
    assert_eq!(get_str(&disabled_c[0], "kind"), Some("round0_failed"));
    assert!(get_str(&disabled_c[0], "path").unwrap().ends_with("broken.cpp"));

    // A judged run lists that entry and plans without it (WP-1028): the assumptions are
    // those of the others, and nothing is published.
    let (out_l, err_l, doc_l, patch_l, _) = run_case("c-listed", true, None, 1, entries_c);
    assert!(out_l.contains("assumptions=on"), "{out_l}");
    assert!(!err_l.contains("placement assumptions requested but disabled"), "{err_l}");
    assert_eq!(get_field(&doc_l, "units_not_parsed"), Some(&Value::Int(1)));
    assert_eq!(patch_l, "");

    // (d) `--only` leaving an observer unselected: disabled, named as unselected, and
    // nothing is published (no whole verification).
    let (out_d, err_d, doc_d, _, _) =
        run_case("d-only", true, Some("first.cpp"), 1, base_entries());
    assert!(out_d.contains("assumptions=off(0 excluded, 1 unselected, 0 failed)"), "{out_d}");
    assert!(
        err_d.contains("placement assumptions requested but disabled")
            && err_d.contains("unselected")
            && err_d.contains("1 observer(s) not selected"),
        "stderr must name unselected observers:\n{err_d}"
    );
    let disabled_d = get_field(get_field(&doc_d, "assumptions").unwrap(), "disabled_by")
        .unwrap()
        .as_array()
        .unwrap();
    assert_eq!(disabled_d.len(), 1, "{disabled_d:?}");
    assert_eq!(get_str(&disabled_d[0], "kind"), Some("unselected"));

    // (e) Assumptions not requested: no diagnostic even when `.S` is present.
    let mut entries_e = base_entries();
    entries_e.push((asm_file.as_path(), vec![]));
    let (out_e, err_e, doc_e, _, _) = run_case("e-not-requested", false, None, 0, entries_e);
    assert!(!out_e.contains("assumptions="), "{out_e}");
    assert!(!err_e.contains("placement assumptions requested but disabled"), "{err_e}");
    let asmp_e = get_field(&doc_e, "assumptions").unwrap();
    assert_eq!(get_field(asmp_e, "requested"), Some(&Value::Bool(false)));
    assert_eq!(get_field(asmp_e, "enabled"), Some(&Value::Bool(false)));
    assert_eq!(get_field(asmp_e, "disabled_by"), Some(&Value::Array(Vec::new())));
}

/// WP-482: a placement-active migration run (exercising survey discover/check/plan
/// and round discover/check/plan) produces byte-identical production shards,
/// summary, and patch across independent runs, and records per-job `cpu_ns`
/// starting from process start.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "runs placement-active fixture twice and compares shards, patch, and cpu_ns"
)]
fn wp482_placement_run_byte_identical_and_cpu_accounted() {
    use slip_exec::store::{Access, Store};
    use slip_model::{Phase, RunRecord};

    let root = test_root("wp482-placement-id");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let header = src.join("placement.h");
    let first = src.join("first.cpp");
    let second = src.join("second.cpp");
    let policy = root.join("policy");
    let db = root.join("compile_commands.json");

    fs::write(
        &header,
        "#ifdef A6_SCOPE\n\
         #define WRAP namespace hidden {\n\
         WRAP\n\
         #undef WRAP\n\
         #define WRAP }\n\
         WRAP\n\
         #endif\n\
         namespace legacy {\n\
         #if 1\n\
         inline int together() { return 4; }\n\
         inline int guarded() { return 5; }\n\
         #endif\n\
         inline int move() { return 1; }\n\
         namespace {\n\
         int stay() { return 2; }\n\
         int other() { return 3; }\n\
         }\n\
         }\n",
    )
    .unwrap();
    for (name, path) in [("first", &first), ("second", &second)] {
        let extra = if name == "first" { "\nint main() { return first() - 15; }\n" } else { "" };
        fs::write(
            path,
            format!(
                "#include \"placement.h\"\n\
                 int {name}() {{ return legacy::move() + legacy::together() + legacy::guarded() + legacy::stay() + legacy::other(); }}{extra}\n"
            ),
        )
        .unwrap();
    }
    fs::write(&policy, "stay legacy::(anonymous namespace)::stay()\nstay legacy::guarded()\n")
        .unwrap();
    write_commands(
        &src,
        &db,
        [(first.as_path(), Some("-UA6_SCOPE")), (second.as_path(), Some("-UA6_SCOPE"))],
    );

    let run_once = |label: &str| {
        let store_dir = root.join(format!("{label}-store"));
        let summary_path = root.join(format!("{label}-summary.json"));
        let patch_path = root.join(format!("{label}.patch"));
        let vfs_path = root.join(format!("{label}-vfs.json"));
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
        for (flag, path) in [
            ("--db", db.as_path()),
            ("--owned", src.as_path()),
            ("--policy", policy.as_path()),
            ("--store", store_dir.as_path()),
            ("--summary", summary_path.as_path()),
            ("--patch", patch_path.as_path()),
            ("--vfs", vfs_path.as_path()),
        ] {
            args.extend([flag.into(), path.as_os_str().to_owned()]);
        }
        args.extend(one_pass(&COMPILED));
        let (code, stdout, stderr) = run_slip_env(&args, Some("1"));
        assert_eq!(code, 0, "{label}: {stdout}\n{stderr}");
        let patch = fs::read_to_string(&patch_path).unwrap();
        let summary = json::parse(&fs::read(&summary_path).unwrap()).unwrap();
        let store = Store::open(&store_dir, Access::Shared).unwrap();
        let plan_id = Digest::from_hex(get_str(&summary, "plan").unwrap()).unwrap();
        let plan =
            slip_model::Plan::from_bytes(&store.read_plan(&plan_id).unwrap().unwrap()).unwrap();
        let mut shard_ids = Vec::new();
        for round in 0..=super::get_u64(&summary, "rounds_run").unwrap() {
            for obs in &plan.observers {
                if let Some(bytes) = store.read_shard(&plan_id, Phase::Map, round, &obs.id).unwrap()
                {
                    shard_ids.push((round, obs.id, slip_model::hash::content_digest(&bytes)));
                }
            }
        }
        // WP-482 item B: verify both survey discover (round 0 probe) and
        // round-1 discover (round 1 probe) shards exist and carry no digest,
        // facts, edits, names, made_by, or lookup sections (kills fall-through).
        for base_round in [0u64, 1u64] {
            let discover_round = (base_round * 4) | (1 << 62);
            for obs in &plan.observers {
                let bytes = store
                    .read_shard(&plan_id, Phase::Map, discover_round, &obs.id)
                    .unwrap()
                    .unwrap_or_else(|| {
                        panic!("missing discover shard for base round {base_round}")
                    });
                let shard = Shard::from_bytes(&bytes).unwrap();
                assert_eq!(shard.outcome.status, slip_model::Status::Ok);
                assert!(shard.digests.is_none(), "discover round {base_round} computed digests");
                assert!(shard.facts.is_none(), "discover round {base_round} extracted facts");
                assert!(shard.edits.is_none(), "discover round {base_round} computed plan edits");
                assert!(shard.names.is_none(), "discover round {base_round} emitted names");
                assert!(shard.made_by.is_none(), "discover round {base_round} stamped made_by");
                assert!(shard.negatives.is_none(), "discover round {base_round} recorded lookups");
                assert!(shard.found.is_none(), "discover round {base_round} recorded found");
            }
        }
        // Inspect run records: verify every completed pass recorded its jobs
        // (Item D's `cpu_ns` start-at-zero invariant is tested deterministically
        // in `slip_exec/tests/worker.rs::wp482_job_zero_cpu_ns_covers_pre_serve_startup_cpu`
        // because individual tiny-fixture worker jobs can finish below one
        // 10 ms `/proc/self/stat` tick once binary hashing is removed).
        let runs_dir = store_dir.join("runs").join(plan_id.to_string());
        let mut jobs_seen = 0u64;
        for entry in fs::read_dir(&runs_dir).unwrap() {
            let run_file = entry.unwrap().path();
            if run_file.extension().and_then(|e| e.to_str()) != Some("run") {
                continue;
            }
            let record = RunRecord::from_bytes(&fs::read(&run_file).unwrap()).unwrap();
            jobs_seen += record.jobs.len() as u64;
        }
        assert!(jobs_seen >= 6, "expected survey/discover/check/plan jobs, saw {jobs_seen}");
        (patch, shard_ids, vfs_path)
    };

    let (patch_a, shards_a, vfs_a) = run_once("run-a");
    let (patch_b, shards_b, _) = run_once("run-b");
    assert!(patch_a.contains("acme::move()"), "expected A6-enabled move:\n{patch_a}");
    assert_eq!(patch_a, patch_b, "patches must be byte-identical");
    assert_eq!(shards_a, shards_b, "production shard content ids must be identical");
    assert_eq!(super::clang_runs_fixture(&first, &root.join("post"), Some(&vfs_a)), 0);
}

// A failed discovery with no other proposals used to emit unit_unknown
// only on stderr. The full survey recovered both members and moved them,
// so exit status, the patch and even the final counts alone missed it.
#[test]
fn wp482_discovery_and_publication_keep_both_friends() {
    for friend in ["friend bool operator==(const H&, const H&) {return true;}", "friend class K;"] {
        let root = test_root("wp482-discover-friend");
        let src = root.join("src");
        fs::create_dir(&src).unwrap();
        fs::write(src.join("h.h"), format!("namespace legacy {{ struct H {{ {friend} }}; }}\n"))
            .unwrap();
        fs::write(src.join("a.cpp"), "#include \"h.h\"\nlegacy::H h;\n").unwrap();
        let db = super::write_cdb(&src, oracle::oracle().as_command_word(), &["a.cpp"]);
        let (code, _, err) = run_slip_env(
            &[
                "migrate".into(),
                "run".into(),
                "--from".into(),
                "legacy".into(),
                "--to".into(),
                "acme".into(),
                "--placement-assumptions".into(),
                "--closed-world".into(),
                COMPILED[0].into(),
                "--owned".into(),
                src.into_os_string(),
                "--db".into(),
                db.into_os_string(),
                "--store".into(),
                root.join("store").into_os_string(),
                "--summary".into(),
                root.join("summary").into_os_string(),
                "--patch".into(),
                root.join("patch").into_os_string(),
            ],
            Some("1"),
        );
        assert_eq!(code, 0, "{err}");
        assert!(!err.contains("unit_unknown"), "{err}");
        let summary = json::parse(&fs::read(root.join("summary")).unwrap()).unwrap();
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        let sides = summary.get("sides").unwrap();
        assert_eq!(sides.get("movers").unwrap().as_array().unwrap().len(), 2);
        assert!(sides.get("stayers").unwrap().as_array().unwrap().is_empty());
        let patch = fs::read_to_string(root.join("patch")).unwrap();
        assert!(patch.contains(&format!("+namespace acme {{ struct H {{ {friend} }}; }}")));
        assert!(patch.contains("+acme::H h;"));
    }
}

fn wp482_normalize_json(value: &Value, root_s: &str) -> Value {
    const VOLATILE_KEYS: &[&str] = &[
        "wall_ns",
        "cpu_ns",
        "peak_rss",
        "peak_rss_max",
        "peak_rss_sum",
        "wall_seconds",
        "rss_bytes",
        "max_rss_bytes",
        "sum_rss_bytes",
        "record_bytes",
        "plan",
        "observer",
        "basis_id",
        "edit_set_id",
        "overlay",
        "tool_kiln",
    ];
    match value {
        Value::Object(entries) => {
            let mut sorted: Vec<(&str, &Value)> =
                entries.iter().map(|(k, v)| (k.as_str(), v)).collect();
            sorted.sort_by_key(|(k, _)| *k);
            let mut out = Vec::with_capacity(sorted.len());
            for (k, v) in sorted {
                if VOLATILE_KEYS.contains(&k) {
                    out.push((k.to_owned(), Value::Str("<normalized>".to_owned())));
                } else if k == "sides"
                    && let Value::Object(side_entries) = v
                {
                    let len_of = |field: &str| -> u64 {
                        side_entries
                            .iter()
                            .find(|(sk, _)| sk == field)
                            .and_then(|(_, sv)| sv.as_array())
                            .map_or(0, |a| a.len() as u64)
                    };
                    out.push((
                        k.to_owned(),
                        Value::Object(vec![
                            ("movers_len".to_owned(), Value::Int(i128::from(len_of("movers")))),
                            ("stayers_len".to_owned(), Value::Int(i128::from(len_of("stayers")))),
                        ]),
                    ));
                } else {
                    out.push((k.to_owned(), wp482_normalize_json(v, root_s)));
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => {
            Value::Array(items.iter().map(|v| wp482_normalize_json(v, root_s)).collect())
        }
        Value::Str(s) => Value::Str(s.replace(root_s, "<root>")),
        other => other.clone(),
    }
}

fn wp482_normalize_hazards(store_dir: &Path, root_s: &str) -> String {
    let mut files: Vec<String> = fs::read_dir(store_dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with("placement-hazards.").then_some(name)
        })
        .collect();
    files.sort();
    let mut out = String::new();
    for fname in files {
        let raw = fs::read_to_string(store_dir.join(&fname)).unwrap().replace(root_s, "<root>");
        let mut normalized = String::new();
        for line in raw.split_inclusive('\n') {
            if let Some(rest) = line.strip_prefix("command=")
                && let Some((hex, tail)) = rest.split_once(' ')
                && hex.len() == 64
                && hex.bytes().all(|b| b.is_ascii_hexdigit())
            {
                normalized.push_str("command=<observer> ");
                normalized.push_str(tail);
            } else {
                normalized.push_str(line);
            }
        }
        out.push_str("=== ");
        out.push_str(&fname);
        out.push_str(" ===\n");
        out.push_str(&normalized);
    }
    out
}

fn wp482_check_main_golden(
    name: &str,
    header: &str,
    source: &str,
    want_patch: &str,
    want_summary_json: &str,
    want_hazards: &str,
    check_hash_counts: bool,
) {
    let root = test_root(&format!("wp482-golden-{name}"));
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let header_path = src.join("tied.h");
    let source_path = src.join("first.cpp");
    let db = root.join("compile_commands.json");
    fs::write(&header_path, header).unwrap();
    fs::write(&source_path, source).unwrap();

    let compiler = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let file_s = source_path.to_string_lossy().into_owned();
    let args_val = Value::Array(
        [compiler, "-std=c++20".to_owned(), "-c".to_owned(), file_s.clone()]
            .into_iter()
            .map(Value::Str)
            .collect(),
    );
    let cdb = Value::Array(vec![Value::Object(vec![
        ("directory".into(), Value::Str(src.to_string_lossy().into_owned())),
        ("file".into(), Value::Str(file_s)),
        ("arguments".into(), args_val),
    ])]);
    fs::write(&db, json::write_pretty(&cdb).unwrap()).unwrap();

    let store_dir = root.join("store");
    let summary_path = root.join("summary.json");
    let patch_path = root.join("out.patch");
    let hash_log_dir = root.join("hash-log");
    if check_hash_counts {
        fs::create_dir_all(&hash_log_dir).unwrap();
    }

    let mut cmd = super::proc::program(super::slip_bin());
    cmd.env("SLIP_HARNESS", "1");
    if check_hash_counts {
        cmd.env("SLIP_IMAGE_HASH_LOG", &hash_log_dir);
    }
    cmd.args([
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
        "--db",
        db.to_str().unwrap(),
        "--owned",
        src.to_str().unwrap(),
        "--store",
        store_dir.to_str().unwrap(),
        "--summary",
        summary_path.to_str().unwrap(),
        "--patch",
        patch_path.to_str().unwrap(),
    ]);
    // The summary goldens are of the runs of several rounds.
    cmd.args(one_pass(&[ORDINARY]));
    let output = cmd.output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{name} failed:\n{stderr}");
    assert!(!stderr.contains("unit_unknown"), "{name} hit unit_unknown:\n{stderr}");

    let root_s = root.to_string_lossy().into_owned();
    let got_patch = fs::read_to_string(&patch_path).unwrap().replace(&root_s, "<root>");
    assert_eq!(got_patch, want_patch, "{name}: patch differs from main golden");

    let got_summary_val =
        wp482_normalize_json(&json::parse(&fs::read(&summary_path).unwrap()).unwrap(), &root_s);
    let want_summary_val = json::parse(want_summary_json.as_bytes()).unwrap();
    assert_eq!(
        got_summary_val, want_summary_val,
        "{name}: normalized summary differs from main golden"
    );

    let got_hazards = wp482_normalize_hazards(&store_dir, &root_s);
    assert_eq!(got_hazards, want_hazards, "{name}: placement-hazards differ from main golden");

    #[cfg(target_os = "linux")]
    if check_hash_counts {
        let mut coord_counts = Vec::new();
        let mut worker_counts = Vec::new();
        for entry in fs::read_dir(&hash_log_dir).unwrap() {
            let entry = entry.unwrap();
            let fname = entry.file_name().to_string_lossy().into_owned();
            let count: usize = fs::read_to_string(entry.path()).unwrap().trim().parse().unwrap();
            if fname.starts_with("coordinator.") {
                coord_counts.push(count);
            } else if fname.starts_with("worker.") {
                worker_counts.push(count);
            }
        }
        assert_eq!(coord_counts, vec![1], "{name}: coordinator must hash its image once");
        assert!(
            worker_counts.len() >= 4,
            "{name}: expected >= 4 workers across survey/placement/plan/verify, got {worker_counts:?}"
        );
        assert!(
            worker_counts.iter().all(|&c| c == 0),
            "{name}: every migrate run worker must accept coordinator hint (0 local hashes), got {worker_counts:?}"
        );
    }
}

/// WP-482 (F1, F2, F4): active macro-defined namespace with a hidden friend
/// operator and a friend class under `--from`, compared byte-for-byte against
/// goldens captured from unmodified main (`600cfd414`) for patch, summary
/// (including A8 records/hazards), and `placement-hazards.*`, while asserting
/// coordinator hashes once and every worker hashes 0 times.
#[test]
fn wp482_golden_active_macro_hidden_friend() {
    wp482_check_main_golden(
        "active_macro_hidden_friend",
        "#define WRAP namespace hidden {\n\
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
         }\n",
        "#include \"tied.h\"\n\
         int main() { legacy::hc a{1}, b{1}; return (a == b) ? legacy::move() + legacy::together() + legacy::guarded() + legacy::stay() - 12 : 1; }\n",
        include_str!("../golden/wp482/active_macro_hidden_friend.patch"),
        include_str!("../golden/wp482/active_macro_hidden_friend.summary.json"),
        include_str!("../golden/wp482/active_macro_hidden_friend.hazards.txt"),
        true,
    );
}

/// WP-482 (F1, F2, F8): active macro-defined namespace with a block-scope
/// `--from` entity (`extern int bx;`) declared ONLY at block scope in `tied.h`
/// (no namespace-scope `bx` definition in `first.cpp`), compared byte-for-byte
/// against main (`600cfd414`) goldens. Dropping `block_scope_ties` from
/// `discover_members` (mutant M1b) fails this test with `unit_unknown`.
#[test]
fn wp482_golden_active_macro_block_scope() {
    wp482_check_main_golden(
        "active_macro_block_scope",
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
        "#include \"tied.h\"\n\
         int main() { return legacy::caller_fn() + legacy::move() + legacy::together() + legacy::guarded() + legacy::stay() - 19; }\n",
        include_str!("../golden/wp482/active_macro_block_scope.patch"),
        include_str!("../golden/wp482/active_macro_block_scope.summary.json"),
        include_str!("../golden/wp482/active_macro_block_scope.hazards.txt"),
        false,
    );
}

/// WP-482 (F1, F2, F8): active macro-defined namespace with a keyless partial
/// specialisation and keyless deduction guide (WJ1), compared byte-for-byte
/// against main (`600cfd414`) goldens.
///
/// Note: for keyless specialisations and deduction guides, dropping
/// `keyless::specialisation_ties` during discovery changes only the dropped
/// discovery census and cannot change `migrate run`'s emitted patch, summary,
/// or hazards; that mutant (M1c) is killed directly by the census-parity unit
/// tests `relocate::discovery_tests::wp482_discover_places_keyless_partial_specialisation`
/// and `relocate::discovery_tests::wp482_discover_places_keyless_deduction_guide`
/// in `crates/slip_refactor/src/relocate/discovery_tests.rs`.
#[test]
fn wp482_golden_active_macro_keyless_spec() {
    wp482_check_main_golden(
        "active_macro_keyless_spec",
        "#define WRAP namespace hidden {\n\
         WRAP\n\
         #undef WRAP\n\
         #define WRAP }\n\
         WRAP\n\
         #define LEGACY_FN(n, v) inline int n() { return v; }\n\
         namespace legacy {\n\
         template <class T> struct Box { T v; };\n\
         template <class T> requires ([] { return true; }()) struct Box<T *> { int m() { return 3; } };\n\
         template <class T> requires ([] { return true; }()) Box(T) -> Box<T>;\n\
         #if 1\n\
         inline int together() { return 4; }\n\
         LEGACY_FN(guarded, 5)\n\
         #endif\n\
         inline int move() { return 1; }\n\
         namespace {\n\
         int stay() { return 2; }\n\
         }\n\
         }\n",
        "#include \"tied.h\"\n\
         int main() { auto b = legacy::Box(1); return b.v + legacy::Box<int *>{}.m() + legacy::move() + legacy::together() + legacy::guarded() + legacy::stay() - 16; }\n",
        include_str!("../golden/wp482/active_macro_keyless_spec.patch"),
        include_str!("../golden/wp482/active_macro_keyless_spec.summary.json"),
        include_str!("../golden/wp482/active_macro_keyless_spec.hazards.txt"),
        false,
    );
}
