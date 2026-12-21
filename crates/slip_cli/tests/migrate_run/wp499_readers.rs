//! Excluded-command records narrow placement only where they have a reader.
use super::{Value, fs, get_field, get_str, json, os, run_slip_env, test_root};

struct Case<'a> {
    name: &'a str,
    source: &'a str,
    flags: &'a [&'a str],
}

fn run(label: &str, cases: &[Case<'_>], check: impl Fn(&Value, &str, &str)) {
    let root = test_root(label);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(root.join("unowned.h"), "#define FOREIGN 42\n").unwrap();
    fs::write(src.join("config.h"), "#define OWNED 1\n").unwrap();
    fs::write(src.join("never.h"), "#define NEVER 42\n").unwrap();
    fs::write(src.join("edit.h"),
        "#ifdef A6_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n#define WRAP }\nWRAP\n#endif\n\
         namespace legacy {\ninline int move() { return 1; }\nnamespace {\nint stay() { return 2; }\nint other() { return 3; }\n}\n}\n").unwrap();
    fs::write(src.join("main.cpp"),
        "#include \"config.h\"\n#include \"edit.h\"\nint main() { return legacy::move() + legacy::stay() + legacy::other(); }\n").unwrap();
    fs::write(root.join("policy"), "stay legacy::(anonymous namespace)::stay()\n").unwrap();
    let entry = |file: &str, flags: &[&str]| {
        let mut argv = vec![Value::Str("clang".into())];
        argv.extend(flags.iter().map(|f| Value::Str((*f).to_owned())));
        argv.extend([Value::Str("-c".into()), Value::Str(file.to_owned())]);
        Value::Object(vec![
            ("file".to_owned(), Value::Str(file.to_owned())),
            ("directory".to_owned(), Value::Str(root.display().to_string())),
            ("arguments".to_owned(), Value::Array(argv)),
        ])
    };
    let mut commands = vec![entry("src/main.cpp", &["-std=c++20", "-UA6_SCOPE"])];
    for case in cases {
        fs::write(root.join(case.name), case.source).unwrap();
        commands.push(entry(case.name, case.flags));
    }
    let db = root.join("compile_commands.json");
    let invoke = |rows: &[Value], run: &str| {
        fs::write(&db, json::write_pretty(&Value::Array(rows.to_vec())).unwrap()).unwrap();
        let patch = root.join(format!("{run}.patch"));
        let summary = root.join(format!("{run}.json"));
        let mut args = os(&[
            "migrate",
            "run",
            "--from",
            "legacy",
            "--to",
            "acme",
            "--closed-world",
            "--placement-assumptions",
            "-j",
            "1",
        ]);
        for (flag, path) in [
            ("--db", db.clone()),
            ("--store", root.join(run)),
            ("--owned", src.clone()),
            ("--summary", summary.clone()),
            ("--policy", root.join("policy")),
            ("--patch", patch.clone()),
        ] {
            args.extend([flag.into(), path.into_os_string()]);
        }
        let (code, stdout, stderr) = run_slip_env(&args, Some("1"));
        assert_eq!(code, 0, "{stdout}\n{stderr}");
        let doc = json::parse(&fs::read(summary).unwrap()).unwrap();
        (doc, fs::read_to_string(patch).unwrap_or_default(), stdout)
    };
    let (doc, patch, stdout) = invoke(&commands, "normal");
    let assumptions = get_field(&doc, "assumptions").unwrap();
    assert_eq!(
        get_field(assumptions, "excluded").unwrap().as_array().unwrap().len(),
        cases.len(),
        "{stdout}"
    );
    check(assumptions, &patch, &stdout);
    if label == "wp499-clear" {
        let (base, original, _) = invoke(&commands[..1], "base");
        assert_eq!(patch, original);
        assert!(patch.contains("acme::move()"), "{patch}");
        assert_eq!(get_field(&doc, "sides").unwrap(), get_field(&base, "sides").unwrap());
        commands.reverse();
        let (reordered, permuted, _) = invoke(&commands, "reverse");
        assert_eq!(get_field(&reordered, "assumptions"), Some(assumptions));
        assert_eq!(patch, permuted);
    }
}

fn rows(assumptions: &Value) -> &[Value] {
    get_field(assumptions, "excluded").unwrap().as_array().unwrap()
}

#[test]
fn clear_preprocessing_keeps_the_same_image_and_is_order_independent() {
    run(
        "wp499-clear",
        &[
            Case { name: "one.S", source: "#include \"unowned.h\"\n.long FOREIGN\n", flags: &[] },
            Case { name: "two.S", source: "#ifdef NEVER\n#endif\n", flags: &[] },
            // Only the driver knows which kind this input requests.
            Case {
                name: "forced.data",
                source: "#if 0\n#include \"absent.h\"\n#endif\n",
                flags: &["-x", "assembler-with-cpp"],
            },
        ],
        |a, _, out| {
            assert!(out.contains("assumptions=on"), "{out}");
            for row in rows(a) {
                assert_eq!(get_str(row, "class"), Some("clear"), "{out}");
            }
        },
    );
}

#[test]
fn direct_skipped_and_probed_owned_files_withhold_their_cut() {
    for (label, source) in [
        ("wp499-direct", "#include \"src/edit.h\"\n"),
        ("wp499-skipped", "#if 0\n#include \"src/edit.h\"\n#endif\n"),
        ("wp499-probed", "#if __has_include(\"src/edit.h\")\n#endif\n"),
    ] {
        run(label, &[Case { name: "assembly.S", source, flags: &[] }], |a, patch, out| {
            assert!(
                out.contains("assumptions=on")
                    && out.contains("touches_run")
                    && out.contains("edit.h"),
                "{out}"
            );
            let row = &rows(a)[0];
            assert_eq!(get_str(row, "class"), Some("touches_run"));
            assert!(
                get_field(row, "files")
                    .unwrap()
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|v| matches!(v,Value::Str(path) if path.ends_with("/edit.h")))
            );
            assert!(!patch.contains("acme::move()"), "{label}: {patch}");
        });
    }
}

#[test]
fn macro_only_header_and_owned_main_do_not_withhold_unrelated_edits() {
    run(
        "wp499-scoped",
        &[Case { name: "src/owned.S", source: "#include \"config.h\"\n.long OWNED\n", flags: &[] }],
        |a, patch, out| {
            assert!(out.contains("assumptions=on") && out.contains("macro=OWNED@"), "{out}");
            let row = &rows(a)[0];
            assert_eq!(get_str(row, "class"), Some("touches_run"), "{out}");
            assert_eq!(get_field(row, "files").unwrap().as_array().unwrap().len(), 2, "{out}");
            assert!(patch.contains("acme::move()") && !patch.contains("owned.S"), "{patch}");
        },
    );
}

#[test]
fn tested_undefined_and_expanded_names_match_owned_definitions() {
    run(
        "wp499-macros",
        &[
            Case { name: "ifdef.S", source: "#ifdef OWNED\n#endif\n", flags: &[] },
            Case { name: "defined.S", source: "#if defined(OWNED)\n#endif\n", flags: &[] },
            Case { name: "expansion.S", source: ".long OWNED\n", flags: &["-DOWNED=3"] },
            Case { name: "inactive.S", source: "#ifdef WRAP\n#endif\n", flags: &[] },
        ],
        |a, patch, out| {
            assert!(
                out.contains("assumptions=on") && patch.contains("acme::move()"),
                "{out}\n{patch}"
            );
            for row in rows(a) {
                assert_eq!(get_str(row, "class"), Some("touches_run"), "{out}");
                let inactive = get_str(row, "path") == Some("inactive.S");
                let definition = &get_field(row, "macros").unwrap().as_array().unwrap()[0];
                assert_eq!(
                    get_str(definition, "name"),
                    Some(if inactive { "WRAP" } else { "OWNED" })
                );
                assert!(get_str(definition, "file").unwrap().ends_with(if inactive {
                    "/edit.h"
                } else {
                    "/config.h"
                }));
                assert!(get_field(row, "files").unwrap().as_array().unwrap().is_empty());
            }
        },
    );
}

#[test]
fn incomplete_preprocessing_is_run_wide_and_names_its_cause() {
    run(
        "wp499-incomplete",
        &[
            Case { name: "missing.S", source: "#include \"missing.h\"\n", flags: &[] },
            Case { name: "error.S", source: "#error incomplete\n", flags: &[] },
            Case {
                name: "unresolved.S",
                source: "#if 0\n#include UNRESOLVED\n#endif\n",
                flags: &[],
            },
        ],
        |a, patch, out| {
            assert!(
                out.contains("assumptions=off(3 excluded") && !patch.contains("acme::move()"),
                "{out}"
            );
            for row in rows(a) {
                assert_eq!(get_str(row, "class"), Some("incomplete"), "{out}");
                let reason = get_str(row, "reason").unwrap();
                let expected = match get_str(row, "path").unwrap() {
                    "missing.S" => "Fatal(pp_file_not_found)",
                    "error.S" => "Error(Some(pp_error_directive))",
                    "unresolved.S" => "unresolved skipped",
                    _ => panic!("{row:?}"),
                };
                assert!(reason.contains(expected), "{out}");
            }
        },
    );
}

#[test]
fn driver_refusal_is_run_wide_and_cannot_be_inferred_from_extension() {
    run(
        "wp499-refused",
        &[
            Case { name: "refused.S", source: ".text\n", flags: &["-x", "assembler"] },
            Case { name: "dependencies.S", source: ".text\n", flags: &["-M"] },
        ],
        |a, patch, out| {
            assert!(
                out.contains("assumptions=off(2 excluded") && !patch.contains("acme::move()"),
                "{out}"
            );
            for row in rows(a) {
                assert_eq!(get_str(row, "class"), Some("not_preprocessable"), "{out}");
            }
            assert!(out.contains("NotPreprocess"), "{out}");
        },
    );
}
