//! Review probes: every route by which an excluded preprocessing entry can
//! read an owned file or test an owned macro must tie it (never `clear`).
use super::{Value, fs, get_field, get_str, json, os, run_slip_env, test_root};

struct Case {
    label: &'static str,
    extra: &'static [(&'static str, &'static str)],
    source: &'static str,
    flags: &'static [&'static str],
    /// The owned file that must be withheld (its site must not be edited).
    file: Option<&'static str>,
    /// The owned macro name that must be tied.
    macro_name: Option<&'static str>,
}

fn run_case(case: &Case) -> Result<String, String> {
    let root = test_root(case.label);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::create_dir(root.join("inc")).unwrap();
    fs::write(root.join("unowned.h"), "#define FOREIGN 42\n").unwrap();
    fs::write(src.join("config.h"), "#define OWNED 1\n").unwrap();
    fs::write(src.join("edit.h"),
        "#ifdef A6_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n#define WRAP }\nWRAP\n#endif\n\
         namespace legacy {\ninline int move() { return 1; }\nnamespace {\nint stay() { return 2; }\nint other() { return 3; }\n}\n}\n").unwrap();
    fs::write(src.join("main.cpp"),
        "#include \"config.h\"\n#include \"edit.h\"\nint main() { return legacy::move() + legacy::stay() + legacy::other(); }\n").unwrap();
    fs::write(root.join("policy"), "stay legacy::(anonymous namespace)::stay()\n").unwrap();
    for (name, text) in case.extra {
        fs::write(root.join(name), text).unwrap();
    }
    fs::write(root.join("probe.S"), case.source).unwrap();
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
    let commands =
        vec![entry("src/main.cpp", &["-std=c++20", "-UA6_SCOPE"]), entry("probe.S", case.flags)];
    let db = root.join("compile_commands.json");
    fs::write(&db, json::write_pretty(&Value::Array(commands)).unwrap()).unwrap();
    let patch = root.join("run.patch");
    let summary = root.join("run.json");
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
        ("--store", root.join("store")),
        ("--owned", src.clone()),
        ("--summary", summary.clone()),
        ("--policy", root.join("policy")),
        ("--patch", patch.clone()),
    ] {
        args.extend([flag.into(), path.into_os_string()]);
    }
    let (code, stdout, stderr) = run_slip_env(&args, Some("1"));
    if code != 0 {
        return Err(format!("exit {code}: {stdout}\n{stderr}"));
    }
    let doc = json::parse(&fs::read(&summary).unwrap()).unwrap();
    if case.label.ends_with("-warm") {
        // The same store again: a warm run must class the entry the same way.
        let first_patch = fs::read_to_string(&patch).unwrap_or_default();
        let (code, stdout2, stderr2) = run_slip_env(&args, Some("1"));
        if code != 0 {
            return Err(format!("warm rerun exit {code}: {stdout2}\n{stderr2}"));
        }
        let again = json::parse(&fs::read(&summary).unwrap()).unwrap();
        if get_field(&again, "assumptions") != get_field(&doc, "assumptions") {
            return Err(format!(
                "warm rerun differs: cold {:?} warm {:?}",
                get_field(&doc, "assumptions").and_then(|a| get_field(a, "excluded")),
                get_field(&again, "assumptions").and_then(|a| get_field(a, "excluded"))
            ));
        }
        if fs::read_to_string(&patch).unwrap_or_default() != first_patch {
            return Err("warm rerun patch differs".to_owned());
        }
    }
    let patch = fs::read_to_string(patch).unwrap_or_default();
    let a = get_field(&doc, "assumptions").unwrap();
    let row = &get_field(a, "excluded").unwrap().as_array().unwrap()[0];
    let class = get_str(row, "class").unwrap_or("?").to_owned();
    let line = stdout
        .lines()
        .filter(|l| l.contains("assumptions=") || l.contains("excluded "))
        .collect::<Vec<_>>()
        .join(" | ");
    let edited = patch.contains("acme::move()");
    let desc = format!("class={class} edited_move={edited} :: {line}");
    if case.label == "zz499-unowned-warm" {
        return if class == "clear" && edited {
            Ok(desc)
        } else {
            Err(format!("control not clear: {desc}"))
        };
    }
    if class == "clear" {
        return Err(format!("FAIL-OPEN classed clear: {desc}"));
    }
    if class == "touches_run" {
        if let Some(file) = case.file {
            let files = get_field(row, "files").unwrap().as_array().unwrap();
            if !files.iter().any(|v| matches!(v, Value::Str(p) if p.ends_with(file))) {
                return Err(format!("owned file {file} not withheld: {desc}"));
            }
            // Only edit.h holds the namespace site; config.h has none.
            if edited && file.ends_with("edit.h") {
                return Err(format!("site in withheld {file} edited: {desc}"));
            }
        }
        if let Some(name) = case.macro_name {
            let macros = get_field(row, "macros").unwrap().as_array().unwrap();
            if !macros.iter().any(|m| get_str(m, "name") == Some(name)) {
                return Err(format!("macro {name} not tied: {desc}"));
            }
        }
    } else if edited {
        return Err(format!("run-wide off but edited: {desc}"));
    }
    Ok(desc)
}

#[test]
fn zz_wp499_every_route_ties_owned_reads() {
    let cases = [
        Case {
            label: "zz499-include-next",
            extra: &[("inc/edit.h", "#include_next <edit.h>\n")],
            source: "#include <edit.h>\n",
            flags: &["-Iinc", "-Isrc"],
            file: Some("/src/edit.h"),
            macro_name: None,
        },
        Case {
            label: "zz499-computed",
            extra: &[],
            source: "#define H \"src/edit.h\"\n#include H\n",
            flags: &[],
            file: Some("/src/edit.h"),
            macro_name: None,
        },
        Case {
            label: "zz499-via-unowned",
            extra: &[("via.h", "#include \"src/edit.h\"\n")],
            source: "#include \"via.h\"\n",
            flags: &[],
            file: Some("/src/edit.h"),
            macro_name: None,
        },
        Case {
            label: "zz499-forced-include",
            extra: &[],
            source: ".text\n",
            flags: &["-include", "src/edit.h"],
            file: Some("/src/edit.h"),
            macro_name: None,
        },
        Case {
            label: "zz499-imacros",
            extra: &[],
            source: ".text\n",
            flags: &["-imacros", "src/edit.h"],
            file: Some("/src/edit.h"),
            macro_name: None,
        },
        Case {
            label: "zz499-embed",
            extra: &[],
            source: ".byte 0\n#embed \"src/edit.h\"\n",
            flags: &[],
            file: Some("/src/edit.h"),
            macro_name: None,
        },
        Case {
            label: "zz499-has-embed",
            extra: &[],
            source: "#if __has_embed(\"src/edit.h\")\n#endif\n",
            flags: &[],
            file: Some("/src/edit.h"),
            macro_name: None,
        },
        Case {
            label: "zz499-has-include-next",
            extra: &[("inc/probe.h", "#if __has_include_next(<edit.h>)\n#endif\n")],
            source: "#include <probe.h>\n",
            flags: &["-Iinc", "-Isrc"],
            file: Some("/src/edit.h"),
            macro_name: None,
        },
        Case {
            label: "zz499-skipped-include-next",
            extra: &[("inc/skip.h", "#if 0\n#include_next <edit.h>\n#endif\n")],
            source: "#include <skip.h>\n",
            flags: &["-Iinc", "-Isrc"],
            file: Some("/src/edit.h"),
            macro_name: None,
        },
        Case {
            label: "zz499-has-include-macro-arg",
            extra: &[],
            source: "#define P \"src/edit.h\"\n#if __has_include(P)\n#endif\n",
            flags: &[],
            file: Some("/src/edit.h"),
            macro_name: None,
        },
        Case {
            label: "zz499-wrong-answer-twin",
            extra: &[],
            source: "#include \"src/edit.h\"\n",
            flags: &["-DA6_SCOPE"],
            file: Some("/src/edit.h"),
            macro_name: None,
        },
        Case {
            label: "zz499-elif-defined",
            extra: &[],
            source: "#if 0\n#elif defined(OWNED)\n#endif\n",
            flags: &[],
            file: None,
            macro_name: Some("OWNED"),
        },
        Case {
            label: "zz499-elif-value",
            extra: &[],
            source: "#if 0\n#elif OWNED\n#endif\n",
            flags: &[],
            file: None,
            macro_name: Some("OWNED"),
        },
        Case {
            label: "zz499-ifndef",
            extra: &[],
            source: "#ifndef OWNED\n#endif\n",
            flags: &[],
            file: None,
            macro_name: Some("OWNED"),
        },
        Case {
            label: "zz499-cmdline-test",
            extra: &[],
            source: "#if OWNED\n#endif\n",
            flags: &["-DOWNED=3"],
            file: None,
            macro_name: Some("OWNED"),
        },
        Case {
            label: "zz499-defined-included",
            extra: &[],
            source: "#include \"src/config.h\"\n#ifdef OWNED\n#endif\n",
            flags: &[],
            file: Some("/src/config.h"),
            macro_name: Some("OWNED"),
        },
    ];
    let cases: Vec<Case> = cases
        .into_iter()
        .chain([
            Case {
                label: "zz499-direct-warm",
                extra: &[],
                source: "#include \"src/edit.h\"\n",
                flags: &[],
                file: Some("/src/edit.h"),
                macro_name: None,
            },
            Case {
                label: "zz499-unowned-warm",
                extra: &[],
                source: "#include \"unowned.h\"\n.long FOREIGN\n",
                flags: &[],
                file: None,
                macro_name: None,
            },
        ])
        .collect();
    let mut failures = Vec::new();
    for case in &cases {
        match run_case(case) {
            Ok(desc) => eprintln!("PASS {}: {desc}", case.label),
            Err(why) => {
                eprintln!("FAIL {}: {why}", case.label);
                failures.push(case.label);
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

/// An owned macro header that only the excluded entry enters: no selected
/// command's census holds its definition, so the entry's own read must tie it.
#[test]
fn zz_wp499_asm_only_owned_macro_is_tied() {
    let case = Case {
        label: "zz499-asm-only-macro",
        extra: &[("src/asm_only.h", "#define ASMONLY 1\n")],
        source: "#include \"src/asm_only.h\"\n.long ASMONLY\n",
        flags: &[],
        file: Some("/src/asm_only.h"),
        macro_name: Some("ASMONLY"),
    };
    let desc = run_case(&case).unwrap_or_else(|why| panic!("{why}"));
    eprintln!("PASS {}: {desc}", case.label);
}
