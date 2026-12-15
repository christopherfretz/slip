//! WP-452. A5 census provenance must follow the exact database command.
use std::collections::BTreeSet;

use super::*;

const HEADER: &str = "#ifdef WP_CONFIG\n#else\n#define WP_CONFIG 17\n#endif\n\
    constexpr int capacity = WP_CONFIG;\n\
    namespace legacy {\ninline int move() { return 1; }\nnamespace {\n\
    int stay() { return 2; }\nint other() { return 3; }\n}\n}\n";
const REDEFINE: &str = "#undef WP_CONFIG\n#define WP_CONFIG 7\n#include \"shared.h\"\n";
const READER: &str = "#include \"shared.h\"\n";
const UNRELATED: &str = "#if 0\n#define WP_CONFIG 7\n#endif\nint unrelated();\n";
// A6 can waive an always-skipped include. Use the same physical directive
// twice, once live and once skipped, so a waiver cannot close this site.
const SKIPPED_INCLUDE: &str =
    "#if __INCLUDE_LEVEL__ == 0\n#include __FILE__\n#endif\nint unrelated();\n";
const PUSH_POP: &str =
    "#pragma push_macro(\"WP_CONFIG\")\n#pragma pop_macro(\"WP_CONFIG\")\nint unrelated();\n";

fn exercise(tag: &str, commands: &[(&str, &str)], reader: &str, expected: &[usize]) {
    let dir = test_root(tag);
    fs::write(dir.join("shared.h"), HEADER).unwrap();
    for (file, source) in commands {
        fs::write(dir.join(file), source).unwrap();
    }
    let files = commands.iter().map(|(file, _)| *file).collect::<Vec<_>>();
    let db = write_cdb(&dir, oracle::oracle().as_command_word(), &files);
    let policy = dir.join("policy");
    fs::write(&policy, "stay legacy::(anonymous namespace)::stay()\n").unwrap();
    let run = |mode: &str| {
        let store = dir.join(format!("store-{mode}"));
        let summary = dir.join(format!("summary-{mode}.json"));
        let output = proc::program(slip_bin())
            .args([
                "migrate",
                "run",
                "--from",
                "legacy",
                "--to",
                "acme",
                "--closed-world",
                "--placement-assumptions",
                "--max-rounds",
                "1",
                "-j",
                "1",
            ])
            .arg("--db")
            .arg(&db)
            .arg("--owned")
            .arg(dir.as_ref())
            .arg("--policy")
            .arg(&policy)
            .arg("--store")
            .arg(&store)
            .arg("--summary")
            .arg(&summary)
            .env("SLIP_HARNESS", "1")
            .env("SLIP_PLACEMENT_HAZARD_CENSUS", mode)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        (store, json::parse(&fs::read(summary).unwrap()).unwrap())
    };
    let (store, on) = run("1");
    if commands.len() == 3 {
        let (control, off) = run("0");
        assert!(!control.join("placement-hazards.1.jsonl").exists());
        assert_same_plan(&on, &off);
        for name in ["basis.1", "pins-explain.1", "stay-explain.1"] {
            assert_eq!(
                fs::read(store.join(name)).unwrap(),
                fs::read(control.join(name)).unwrap(),
                "{name}"
            );
        }
    }
    let census = fs::read_to_string(store.join("placement-hazards.1.jsonl")).unwrap();
    assert_census(&census, dir.as_ref(), commands, reader, expected);
}

fn assert_same_plan(on: &Value, off: &Value) {
    for field in ["plan", "assumptions", "sides", "stop_reason"] {
        assert_eq!(on.get(field).unwrap(), off.get(field).unwrap(), "{field}");
    }
    let round = |report: &Value| report.get("rounds").unwrap().as_array().unwrap()[0].clone();
    let (a, b) = (round(on), round(off));
    for field in ["basis_id", "edit_set_id", "movers", "pins_added", "stayers"] {
        assert_eq!(a.get(field).unwrap(), b.get(field).unwrap(), "{field}");
    }
}

fn assert_census(
    census: &str,
    dir: &Path,
    commands: &[(&str, &str)],
    reader: &str,
    expected: &[usize],
) {
    let main = dir.join(reader);
    let mut found = false;
    for line in census.lines() {
        let row = json::parse(line.as_bytes()).unwrap();
        if get_str(&row, "main") != main.to_str() || get_str(&row, "query") != Some("edit") {
            continue;
        }
        for hazard in row.get("hazards").unwrap().as_array().unwrap() {
            if get_str(hazard, "rule") != Some("A5ExternalMacro")
                || hazard.get("waived") != Some(&Value::Bool(false))
            {
                continue;
            }
            found = true;
            let records = hazard.get("a5_unknown_provenance").unwrap().as_array().unwrap();
            let mut origins = BTreeSet::new();
            for record in records {
                let origin = record.get("origin_tu").unwrap();
                let cmd = get_str(origin, "command_tag").unwrap();
                assert_eq!(get_str(origin, "working_directory"), dir.to_str());
                let i = cmd.strip_prefix("0:").unwrap().parse::<usize>().unwrap();
                assert_eq!(get_str(origin, "main_file"), dir.join(commands[i].0).to_str());
                assert!(
                    record
                        .get("names")
                        .unwrap()
                        .as_array()
                        .unwrap()
                        .contains(&Value::Str("WP_CONFIG".to_owned()))
                );
                let (source, cause) = match commands[i].1 {
                    SKIPPED_INCLUDE => ("neutrality", "NeverEnteredHeader"),
                    PUSH_POP => ("neutrality", "PushPopMacro"),
                    _ if commands.len() == 1 => ("placement", "undef-redef-chain"),
                    _ => ("neutrality", "SkippedDefine"),
                };
                assert_eq!(get_str(record, "source"), Some(source));
                assert_eq!(get_str(record, "cause"), Some(cause));
                assert_directives(record, &dir.join(commands[i].0), commands[i].1);
                assert!(origins.insert(i), "duplicate origin {cmd}");
            }
            assert_eq!(origins, expected.iter().copied().collect(), "{line}");
        }
    }
    assert!(found, "missing unwaived A5 hazard in {reader}: {census}");
}

fn assert_directives(record: &Value, main: &Path, source: &str) {
    let mut sites = BTreeSet::new();
    let directives = record.get("directives").unwrap().as_array().unwrap();
    for directive in directives {
        let site = directive.get("site").unwrap();
        if get_str(site, "file") != main.to_str() {
            continue;
        }
        assert_eq!(get_str(directive, "name"), Some("WP_CONFIG"));
        let skipped = matches!(source, UNRELATED | SKIPPED_INCLUDE);
        assert_eq!(directive.get("skipped"), Some(&Value::Bool(skipped)));
        let range = site.get("byte_range").unwrap().as_array().unwrap();
        sites.insert((
            get_str(directive, "kind").unwrap(),
            get_u64(site, "line").unwrap(),
            range[0].as_u64().unwrap(),
            range[1].as_u64().unwrap(),
        ));
    }
    let expected = match source {
        SKIPPED_INCLUDE => BTreeSet::from([("include", 2, 27, 44)]),
        PUSH_POP => BTreeSet::from([("push_pop_macro", 1, 0, 31), ("push_pop_macro", 2, 32, 62)]),
        UNRELATED => BTreeSet::from([("define", 2, 6, 25)]),
        REDEFINE => BTreeSet::from([("undef", 1, 0, 16), ("define", 2, 17, 36)]),
        _ => panic!("unexpected contributing command {}", main.display()),
    };
    assert_eq!(sites, expected, "directives for {}", main.display());
    if matches!(source, SKIPPED_INCLUDE | PUSH_POP) {
        assert_eq!(directives.len(), expected.len(), "extra directive in {record:?}");
    }
}

#[test]
fn wp230_local_unknown_without_a_database_name_check() {
    exercise("a5-local", &[("a.cpp", REDEFINE)], "a.cpp", &[0]);
}

#[test]
fn wp230_shared_header_imports_the_other_commands_directive() {
    exercise("a5-import", &[("a.cpp", REDEFINE), ("b.cpp", READER)], "b.cpp", &[0]);
}

#[test]
fn wp230_both_contributing_commands_survive_closure() {
    exercise(
        "a5-both",
        &[("a.cpp", REDEFINE), ("b.cpp", READER), ("c.cpp", REDEFINE)],
        "b.cpp",
        &[0, 2],
    );
}

#[test]
fn wp230_a_command_that_never_reads_the_header_can_veto_the_name() {
    exercise("a5-unrelated", &[("a.cpp", UNRELATED), ("b.cpp", READER)], "b.cpp", &[0]);
}

#[test]
fn wp230_skipped_include_is_the_only_directive_for_the_imported_unknown() {
    exercise("a5-include", &[("a.cpp", SKIPPED_INCLUDE), ("b.cpp", READER)], "b.cpp", &[0]);
}

#[test]
fn wp230_push_and_pop_macro_each_keep_their_directive_site() {
    exercise("a5-pragma", &[("a.cpp", PUSH_POP), ("b.cpp", READER)], "b.cpp", &[0]);
}
