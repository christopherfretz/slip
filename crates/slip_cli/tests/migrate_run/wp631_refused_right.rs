//! Programs that the move does not change, and that the gate refuses all the
//! same (`spec/landed/migrate/WP-631.md`): a unit can start two variables in
//! an order that no value depends on. The exits of each program are the same
//! before and after the move, with g++ 14.2 and clang 19.1.
//!
//! All programs of a standard are units of one run, so 6 runs do.

use std::collections::BTreeSet;

use super::*;

/// `== name | outcome | standards` starts a program, `-- file` one of its
/// files. The outcome is the reason of its finding, or `published`.
const PROGRAMS: &str = include_str!("../golden/wp631/right_programs.txt");

struct Right {
    name: &'static str,
    outcome: &'static str,
    files: Vec<(&'static str, String)>,
}

fn programs(standard: &str) -> Vec<Right> {
    let mut all: Vec<(Right, bool)> = Vec::new();
    for line in PROGRAMS.lines() {
        if let Some(head) = line.strip_prefix("== ") {
            let [name, outcome, standards] = head.split(" | ").collect::<Vec<_>>()[..] else {
                panic!("{line}")
            };
            let here = standards.split(' ').any(|s| s == standard);
            all.push((Right { name, outcome, files: Vec::new() }, here));
        } else if let Some((program, _)) = all.last_mut() {
            if let Some(name) = line.strip_prefix("-- ") {
                program.files.push((name, String::new()));
            } else {
                let (_, text) = program.files.last_mut().unwrap();
                text.push_str(line);
                text.push('\n');
            }
        }
    }
    all.into_iter().filter_map(|(p, here)| here.then_some(p)).collect()
}

/// One run over `programs`: a folder for each, and one for its `d.h`, which
/// is read-only.
fn run(programs: &[Right], standard: &str, tag: &str, options: &[String]) -> (Value, String) {
    let root = test_root(&format!("wp631-right{tag}-{standard}"));
    let clang = oracle::oracle().as_command_word().display();
    let mut entries = Vec::new();
    for p in programs {
        let (src, dep) = (root.join("src").join(p.name), root.join("dep").join(p.name));
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&dep).unwrap();
        for (name, text) in &p.files {
            fs::write(if *name == "d.h" { &dep } else { &src }.join(name), text).unwrap();
            if Path::new(name).extension().is_some_and(|e| e == "cpp") {
                let (src, dep) = (src.display(), dep.display());
                entries.push(format!(
                    r#"{{"directory":"{src}","file":"{name}","arguments":["{clang}","-std={standard}","-I{dep}","-c","{name}"]}}"#
                ));
            }
        }
    }
    let cdb = root.join("cdb.json");
    fs::write(&cdb, format!("[{}]", entries.join(","))).unwrap();
    let mut args = os(&["migrate", "run", "-j", "2", "--from", "legacy", "--to", "acme"]);
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", root.join("src")),
        ("--readonly", root.join("dep")),
        ("--store", root.join("store")),
        ("--summary", root.join("summary.json")),
        ("--patch", root.join("final.patch")),
    ] {
        args.push(flag.into());
        args.push(path.into_os_string());
    }
    args.extend(
        options.iter().map(|o| o.replace("SRC", root.join("src").to_str().unwrap()).into()),
    );
    let (rc, stdout, stderr) = run_slip_env(&args, Some("1"));
    assert_eq!(rc, 0, "{stdout}{stderr}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    (summary, fs::read_to_string(root.join("final.patch")).unwrap())
}

/// The finding of each program that has one: its reason, and whether it is
/// accepted.
fn findings(summary: &Value) -> BTreeSet<(String, String, bool)> {
    let gate = get_field(summary, "startup_order").unwrap();
    let Some(Value::Array(rows)) = get_field(gate, "units") else { panic!() };
    rows.iter()
        .map(|r| {
            let main = Path::new(get_str(r, "main").unwrap());
            let name = main.parent().unwrap().file_name().unwrap().to_str().unwrap();
            let accepted = get_field(r, "accepted_by") != Some(&Value::Null);
            (name.to_owned(), get_str(r, "why").unwrap().to_owned(), accepted)
        })
        .collect()
}

#[track_caller]
fn refused_and_accepted_by_name(standard: &str, count: usize) {
    let programs = programs(standard);
    let known = |accepted| -> BTreeSet<_> {
        programs
            .iter()
            .filter(|p| p.outcome != "published")
            .map(|p| (p.name.to_owned(), p.outcome.to_owned(), accepted))
            .collect()
    };
    let (summary, patch) = run(&programs, standard, "", &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("startup_order_unproven"));
    assert_eq!(patch, "", "nothing is published");
    assert_eq!(findings(&summary), known(false), "{standard}");
    assert_eq!(known(false).len(), count, "{standard}");

    let names: Vec<String> = known(true)
        .iter()
        .flat_map(|(name, ..)| ["--allow-startup-order".to_owned(), format!("SRC/{name}")])
        .collect();
    let (summary, patch) = run(&programs, standard, "-accepted", &names);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(findings(&summary), known(true), "{standard}");
    for p in &programs {
        assert!(patch.contains(&format!("/{}/", p.name)), "{} is moved", p.name);
    }
}

#[test]
fn right_programs_are_refused_and_accepted_by_name_cxx17() {
    refused_and_accepted_by_name("c++17", 188);
}

#[test]
fn right_programs_are_refused_and_accepted_by_name_cxx20() {
    refused_and_accepted_by_name("c++20", 201);
}

#[test]
fn right_programs_are_refused_and_accepted_by_name_cxx23() {
    refused_and_accepted_by_name("c++23", 201);
}
