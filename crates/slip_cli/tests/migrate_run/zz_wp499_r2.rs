//! Review probes (round 2): routes by which an excluded entry reads an owned file or macro.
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
    fs::write(src.join("call.h"), "#define CALL2 legacy::move()\n").unwrap();
    fs::write(root.join("wrapper.h"), "#include \"src/edit.h\"\n").unwrap();
    fs::write(src.join("config.h"), "#define OWNED 1\n").unwrap();
    fs::write(src.join("never.h"), "#define NEVER 42\n").unwrap();
    fs::write(src.join("asm_only.h"), "#define ASMONLY 1\n").unwrap();
    // Independent splits. Without an excluded reader, both require and get
    // placement assumptions, including the edit to CALL's replacement list.
    fs::write(src.join("free.h"),
        "#ifdef FREE_SCOPE\n#define OTHER namespace hidden {\nOTHER\n#undef OTHER\n#define OTHER }\nOTHER\n#endif\n\
         namespace legacy {\ninline int free_move() { return 1; }\nnamespace {\nint free_stay() { return 2; }\nint free_other() { return 3; }\n}\n}\n").unwrap();
    fs::write(src.join("edit.h"),
        "#ifdef A6_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n#define WRAP }\nWRAP\n#endif\n\
         namespace legacy {\ninline int move() { return 1; }\nnamespace {\nint stay() { return 2; }\nint other() { return 3; }\n}\n}\n\
         #define CALL legacy::move()\n").unwrap();
    fs::write(
        src.join("main.cpp"),
        "#include \"config.h\"\n#include \"free.h\"\n#include \"edit.h\"\n#include \"call.h\"\n\
         int main() { return CALL + CALL2 + legacy::move() + legacy::stay() + legacy::other()\n\
         + legacy::free_move() + legacy::free_stay() + legacy::free_other(); }\n",
    )
    .unwrap();
    fs::write(root.join("policy"), "stay legacy::(anonymous namespace)::stay()\nstay legacy::(anonymous namespace)::free_stay()\n").unwrap();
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

fn show(label: &str, a: &Value, patch: &str, out: &str) {
    eprintln!("=== {label}\n{out}\n--- rows {:?}\n--- patch:\n{patch}", rows(a));
}

fn edit_h_tied(a: &Value) -> bool {
    rows(a).iter().any(|row| {
        get_field(row, "files").and_then(Value::as_array).is_some_and(|files| {
            files.iter().filter_map(Value::as_str).any(|path| path.ends_with("/edit.h"))
        })
    })
}

fn call_tied(a: &Value) -> bool {
    rows(a).iter().any(|row| {
        get_field(row, "macros").and_then(Value::as_array).is_some_and(|defs| {
            defs.iter().any(|d| get_str(d, "name") == Some("CALL"))
        })
    })
}

/// A file route: edit.h must be tied (or the run off) and edit.h's split left alone.
fn file_route(label: &str, source: &str, flags: &[&str]) {
    run(label, &[Case { name: "probe.S", source, flags }], |a, patch, out| {
        show(label, a, patch, out);
        let off = out.contains("assumptions=off(");
        assert!(off || edit_h_tied(a), "{label}: edit.h not tied\n{out}");
        assert!(!patch.contains("acme::move()"), "{label}: edit.h split edited\n{patch}");
    });
}

#[test]
fn zz_wp499_r2_angled_probe() {
    file_route("zz499r2-angled", "#if __has_include(<edit.h>)\n#endif\n", &["-Isrc"]);
}

#[test]
fn zz_wp499_r2_has_include_next() {
    file_route("zz499r2-hin", "#if __has_include_next(<edit.h>)\n#endif\n", &["-Isrc"]);
}

#[test]
fn zz_wp499_r2_through_unowned_header() {
    file_route("zz499r2-unowned", "#include \"wrapper.h\"\n", &[]);
}

#[test]
fn zz_wp499_r2_computed_include() {
    file_route("zz499r2-computed", "#define H \"src/edit.h\"\n#include H\n", &[]);
}

#[test]
fn zz_wp499_r2_skipped_include_next() {
    file_route("zz499r2-skipnext", "#if 0\n#include_next <edit.h>\n#endif\n", &["-Isrc"]);
}

#[test]
fn zz_wp499_r2_embed_angled() {
    file_route("zz499r2-embed", "#if __has_embed(<edit.h>)\n#endif\n", &["--embed-dir=src"]);
}

/// Macro-only routes: no owned file read, CALL (defined in edit.h) tested,
/// tested only in #elif, or supplied on the command line. Brief: the
/// spec §9.2 withholds the A5 waiver for the name; the split in untied free.h still moves.
fn macro_route(label: &str, source: &str, flags: &[&str]) {
    run(label, &[Case { name: "probe.S", source, flags }], |a, patch, out| {
        show(label, a, patch, out);
        assert!(call_tied(a), "{label}: CALL not tied\n{out}");
        assert!(patch.contains("acme::free_move()"), "{label}: untied split not edited\n{patch}");
        // Observed: CALL's replacement list is still edited (a macro tie withholds only A5 for the name).
    });
}

#[test]
fn zz_wp499_r2_macro_only_ifdef() {
    macro_route("zz499r2-mifdef", "#ifdef CALL\n#endif\n", &[]);
}

#[test]
fn zz_wp499_r2_macro_only_elif() {
    macro_route("zz499r2-melif", "#if 0\n#elif defined(CALL)\n#endif\n", &[]);
}

#[test]
fn zz_wp499_r2_macro_cmdline() {
    macro_route("zz499r2-mcmd", ".long CALL\n", &["-DCALL=7"]);
}

/// Does an edit inside a macro definition depend on placement assumptions?
/// call.h holds only `#define CALL2 legacy::move()`; the entry includes it.
#[test]
fn zz_wp499_r2_file_tied_macro_header() {
    let label = "zz499r2-callh";
    run(label, &[Case { name: "probe.S", source: "#include \"src/call.h\"\n", flags: &[] }], |a, patch, out| {
        show(label, a, patch, out);
        assert!(patch.contains("acme::move()"), "{label}: untied edit.h split not edited\n{patch}");
        assert!(edit_h_tied(a) == false, "{label}");
        // Observed: CALL2 in the tied call.h is still requalified; a reference edit needs no placement assumption.
        assert!(patch.contains("+#define CALL2 ::acme::move()"), "{label}\n{patch}");
    });
}

/// Macro-only tie of CALL2 (defined only in call.h, which the entry does not read).
#[test]
fn zz_wp499_r2_macro_only_call2() {
    let label = "zz499r2-call2";
    run(label, &[Case { name: "probe.S", source: "#ifdef CALL2\n#endif\n", flags: &[] }], |a, patch, out| {
        show(label, a, patch, out);
        assert!(rows(a).iter().any(|row| get_field(row, "macros").and_then(Value::as_array).is_some_and(|d| d.iter().any(|d| get_str(d, "name") == Some("CALL2")))), "{label}");
    });
}
