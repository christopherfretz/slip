//! `spec/migrate.md` §9.2. Excluded-command records narrow placement only where they have a reader.
use super::{Value, fs, get_field, get_str, json, one_pass, oracle, os, run_slip_env, test_root};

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
    fs::write(src.join("asm_only.h"), "#define ASMONLY 1\n").unwrap();
    // Independent splits. Without an excluded reader, both require and get
    // placement assumptions, including the edit to CALL's replacement list.
    write_free_header(&src);
    fs::write(src.join("edit.h"),
        "#ifdef A6_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n#define WRAP }\nWRAP\n#endif\n\
         namespace legacy {\ninline int move() { return 1; }\nnamespace {\nint stay() { return 2; }\nint other() { return 3; }\n}\n}\n\
         #define CALL legacy::move()\n").unwrap();
    fs::write(
        src.join("main.cpp"),
        "#include \"config.h\"\n#include \"free.h\"\n#include \"edit.h\"\n\
         int main() { return CALL + legacy::move() + legacy::stay() + legacy::other()\n\
         + legacy::free_move() + legacy::free_stay() + legacy::free_other(); }\n",
    )
    .unwrap();
    fs::write(root.join("policy"), "stay legacy::(anonymous namespace)::stay()\nstay legacy::(anonymous namespace)::free_stay()\n").unwrap();
    run_cases(&root, &["src/main.cpp"], cases, label == "wp499-clear", check);
}

fn write_free_header(src: &std::path::Path) {
    fs::write(src.join("free.h"),
        "#ifdef FREE_SCOPE\n#define OTHER namespace hidden {\nOTHER\n#undef OTHER\n#define OTHER }\nOTHER\n#endif\n\
         namespace legacy {\ninline int free_move() { return 1; }\nnamespace {\nint free_stay() { return 2; }\nint free_other() { return 3; }\n}\n}\n").unwrap();
}

fn run_cases(
    root: &std::path::Path,
    units: &[&str],
    cases: &[Case<'_>],
    compare_base: bool,
    check: impl Fn(&Value, &str, &str),
) {
    let src = root.join("src");
    let compiler = oracle::oracle().as_command_word().to_string_lossy().into_owned();
    let entry = |file: &str, flags: &[&str]| {
        let mut argv = vec![Value::Str(compiler.clone())];
        argv.extend(flags.iter().map(|f| Value::Str((*f).to_owned())));
        argv.extend([Value::Str("-c".into()), Value::Str(file.to_owned())]);
        Value::Object(vec![
            ("file".to_owned(), Value::Str(file.to_owned())),
            ("directory".to_owned(), Value::Str(root.display().to_string())),
            ("arguments".to_owned(), Value::Array(argv)),
        ])
    };
    let mut commands: Vec<_> =
        units.iter().map(|file| entry(file, &["-std=c++20", "-UA6_SCOPE"])).collect();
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
            "--placement-assumptions",
            "-j",
            "1",
        ]);
        args.extend(one_pass(&[]));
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
    if compare_base {
        let (base, original, _) = invoke(&commands[..units.len()], "base");
        assert_eq!(patch, original);
        assert!(patch.contains("acme::move()") && patch.contains("acme::free_move()"), "{patch}");
        assert!(patch.contains("+#define CALL ::acme::move()"), "{patch}");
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
    // The digest refuses the reader: `StayInUnnamedNamespace`.
    let _judge = one_pass::by_compiler();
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
            assert!(out.contains("assumptions=on(withheld 0 files, 0 macros)"), "{out}");
            for row in rows(a) {
                assert_eq!(get_str(row, "class"), Some("clear"), "{out}");
            }
        },
    );
}

#[test]
fn direct_skipped_and_probed_owned_files_withhold_their_cut() {
    // The digest refuses the reader: `StayInUnnamedNamespace`.
    let _judge = one_pass::by_compiler();
    for (label, source) in [
        // Unlike a header lookup, an embed probe need not create a file
        // buffer. Its tie depends on the consulted path alone.
        ("wp499-embed-probe", "#if __has_embed(\"src/edit.h\")\n#endif\n"),
        ("wp499-direct", "#include \"src/edit.h\"\n"),
        ("wp499-skipped", "#if 0\n#include \"src/edit.h\"\n#endif\n"),
        ("wp499-probed", "#if __has_include(\"src/edit.h\")\n#endif\n"),
    ] {
        run(label, &[Case { name: "assembly.S", source, flags: &[] }], |a, patch, out| {
            assert!(
                out.contains("assumptions=on(withheld 1 files, 0 macros)")
                    && out.contains("touches_run")
                    && out.contains("edit.h"),
                "{out}"
            );
            let row = &rows(a)[0];
            assert_file(row, "/edit.h");
            assert_scoped_patch(patch);
        });
    }
}

fn assert_scoped_patch(patch: &str) {
    assert!(!patch.contains("acme::move()") && !patch.contains("/edit.h"), "{patch}");
    assert!(patch.contains("acme::free_move()") && patch.contains("/free.h"), "{patch}");
}

fn assert_file(row: &Value, file: &str) {
    assert_eq!(get_str(row, "class"), Some("touches_run"), "{row:?}");
    let files = get_field(row, "files").unwrap().as_array().unwrap();
    assert!(files.iter().filter_map(Value::as_str).any(|path| path.ends_with(file)), "{row:?}");
}

fn assert_macro(row: &Value, name: &str, file: &str) {
    let definitions = get_field(row, "macros").unwrap().as_array().unwrap();
    assert!(
        definitions.iter().any(|d| {
            get_str(d, "name") == Some(name) && get_str(d, "file").unwrap().ends_with(file)
        }),
        "{row:?}"
    );
}

#[test]
fn assembly_takes_the_opposite_conditional_arm() {
    // The digest refuses the reader: `StayInUnnamedNamespace`.
    let _judge = one_pass::by_compiler();
    run(
        "wp499-wrong-answer",
        &[Case { name: "probe.S", source: "#include \"src/edit.h\"\n", flags: &["-DA6_SCOPE"] }],
        |a, patch, _| {
            let row = &rows(a)[0];
            assert_macro(row, "WRAP", "/edit.h");
            assert_file(row, "/edit.h");
            assert_scoped_patch(patch);
        },
    );
}

#[test]
fn owned_definition_seen_only_by_assembly_is_tied() {
    // The digest refuses the reader: `StayInUnnamedNamespace`.
    let _judge = one_pass::by_compiler();
    run(
        "wp499-asm-only",
        &[Case {
            name: "probe.S",
            source: "#include \"src/asm_only.h\"\n.long ASMONLY\n",
            flags: &[],
        }],
        |a, patch, _| {
            let row = &rows(a)[0];
            assert_macro(row, "ASMONLY", "/asm_only.h");
            assert_file(row, "/asm_only.h");
            assert!(patch.contains("acme::move()"), "{patch}");
        },
    );
}

#[test]
fn defined_and_undefined_reads_withhold_the_macro_edit_but_leave_the_other_split() {
    // The digest refuses the reader: `StayInUnnamedNamespace`.
    let _judge = one_pass::by_compiler();
    // Includes define CALL. A probe consults the same file without defining
    // CALL. Each reader must identify the same owned definition.
    for (label, prefix, expand) in [
        ("wp499-defined", "#include \"src/edit.h\"\n", true),
        ("wp499-undefined", "#if __has_include(\"src/edit.h\")\n#endif\n", false),
    ] {
        let ifdef = format!("{prefix}#ifdef CALL\n#endif\n");
        let defined = format!("{prefix}#if defined(CALL)\n#endif\n");
        let expansion = format!("{prefix}.long CALL\n");
        let mut cases = vec![
            Case { name: "ifdef.S", source: &ifdef, flags: &[] },
            Case { name: "defined.S", source: &defined, flags: &[] },
        ];
        if expand {
            cases.push(Case { name: "expansion.S", source: &expansion, flags: &[] });
        }
        run(label, &cases, |a, patch, out| {
            assert!(out.contains("assumptions=on(withheld 1 files, 1 macros)"), "{out}");
            for row in rows(a) {
                assert_file(row, "/edit.h");
                assert_macro(row, "CALL", "/edit.h");
            }
            assert_scoped_patch(patch);
            assert!(!patch.contains("-#define CALL"), "{patch}");
        });
    }
}

#[test]
fn macro_only_header_and_owned_main_do_not_withhold_unrelated_edits() {
    // The digest refuses the reader: `StayInUnnamedNamespace`.
    let _judge = one_pass::by_compiler();
    run(
        "wp499-scoped",
        &[Case { name: "src/owned.S", source: "#include \"config.h\"\n.long OWNED\n", flags: &[] }],
        |a, patch, out| {
            assert!(
                out.contains("assumptions=on(withheld 2 files, 1 macros)")
                    && out.contains("macro=OWNED@"),
                "{out}"
            );
            let row = &rows(a)[0];
            assert_eq!(get_str(row, "class"), Some("touches_run"), "{out}");
            assert_eq!(get_field(row, "files").unwrap().as_array().unwrap().len(), 2, "{out}");
            assert!(patch.contains("acme::move()") && !patch.contains("owned.S"), "{patch}");
        },
    );
}

#[test]
fn tested_undefined_and_expanded_names_match_owned_definitions() {
    // The digest refuses the reader: `StayInUnnamedNamespace`.
    let _judge = one_pass::by_compiler();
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
                out.contains("assumptions=on(withheld 0 files, 2 macros)")
                    && patch.contains("acme::move()"),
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
                out.contains("assumptions=off(3 excluded")
                    && !patch.contains("acme::move()")
                    && !patch.contains("acme::free_move()"),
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
                out.contains("assumptions=off(2 excluded")
                    && !patch.contains("acme::move()")
                    && !patch.contains("acme::free_move()"),
                "{out}"
            );
            for row in rows(a) {
                assert_eq!(get_str(row, "class"), Some("not_preprocessable"), "{out}");
            }
            assert!(out.contains("NotPreprocess"), "{out}");
        },
    );
}

#[test]
fn a5_split_depends_on_a_name_tested_without_including_its_header() {
    // The digest refuses the reader: `StayInUnnamedNamespace`.
    let _judge = one_pass::by_compiler();
    for (label, name, tied) in
        [("wp499-a5-clear", "UNRELATED", false), ("wp499-a5-tied", "PATH_MAX", true)]
    {
        let root = test_root(label);
        let src = root.join("src");
        fs::create_dir(&src).unwrap();
        // A macro-opened root needs the fleet certificate. A plain opening
        // could also move on an independently closed A8 witness.
        fs::write(
            src.join("edit.h"),
            "#ifndef PATH_MAX\n#define PATH_MAX 4096\n#endif\nconstexpr int size = PATH_MAX;\n\
             #define OPEN_LEGACY namespace legacy {\n#define CLOSE_LEGACY }\nOPEN_LEGACY\n\
             int stay() { return 2; }\nint move() { return 1; }\nCLOSE_LEGACY\n",
        )
        .unwrap();
        fs::write(
            src.join("main.cpp"),
            "#include \"edit.h\"\nint main() { return legacy::move() + legacy::stay(); }\n",
        )
        .unwrap();
        write_free_header(&src);
        fs::write(src.join("spare.cpp"), "#include \"free.h\"\nint spare() { return legacy::free_move() + legacy::free_stay() + legacy::free_other(); }\n").unwrap();
        fs::write(
            root.join("policy"),
            "stay legacy::stay()\nstay legacy::(anonymous namespace)::free_stay()\n",
        )
        .unwrap();
        run_cases(
            &root,
            &["src/main.cpp", "src/spare.cpp"],
            &[Case { name: "probe.S", source: &format!("#ifdef {name}\n#endif\n"), flags: &[] }],
            false,
            |a, patch, out| {
                let row = &rows(a)[0];
                let a5 = get_field(a, "a5").unwrap();
                let allowed = get_field(a5, "allowed").unwrap().as_array().unwrap();
                assert_eq!(allowed.contains(&Value::Str("PATH_MAX".into())), !tied, "{a5:?}");
                if tied {
                    assert!(out.contains("assumptions=on(withheld 0 files, 1 macros)"), "{out}");
                    assert_eq!(get_str(row, "class"), Some("touches_run"));
                    assert_macro(row, "PATH_MAX", "/edit.h");
                    assert_scoped_patch(patch);
                } else {
                    assert_eq!(get_str(row, "class"), Some("clear"));
                    assert!(patch.contains("+} namespace acme { int move()"), "{patch}");
                    assert!(
                        patch.contains("acme::move()") && patch.contains("acme::free_move()"),
                        "{patch}"
                    );
                }
            },
        );
    }
}
