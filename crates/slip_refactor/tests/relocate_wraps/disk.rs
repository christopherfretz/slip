//! The 28 M4-M1b INDEX cases from archived WP-194, plus its embedded-owner
//! witnesses. The launcher runs the current CLI verifier on each cured image.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use slip_model::json::{self, Value};

use crate::common::migrate_driver::{cases_for_package, migrate_fixtures_dir};
use crate::wraps_driver::{Variant, Views, observe, observe_with_declare_failure, rule};

// Each row pins the planner rounds, image bytes, and available compiler and verifier outcomes.
// `move-two-observers-agree` wraps in round 1: view `[]` skips `#ifdef HAVE_STAYER`
// holding the plain function definition `constexpr int s() { return 2; }`, and Kiln
// WP-5400 (Kiln -1883) certifies such arms, so H2 admits the cut after `#endif`
// without A6. From Kiln 833461032d until then, Kiln WP-5350's `DeclarationBraces`
// check refused that cut and the row was `refuse-cure`.
const EXPECTED: &str = include_str!("disk.tsv");

fn assert_observation(name: &str, observed: &str) {
    let mut rows = EXPECTED.lines().filter(|line| line.split('\t').nth(1) == Some(name));
    let expected = rows.next().unwrap_or_else(|| panic!("{name}: missing expectation"));
    assert!(rows.next().is_none(), "{name}: duplicate expectation");
    assert_eq!(observed, expected, "{name}");
}

fn read_pre(root: &Path) -> Vec<(String, String)> {
    fn visit(root: &Path, dir: &Path, files: &mut BTreeMap<String, String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                visit(root, &path, files);
            } else {
                assert!(kind.is_file(), "unexpected input {}", path.display());
                let name = path.strip_prefix(root).unwrap().to_str().unwrap().to_owned();
                files.insert(name, fs::read_to_string(path).unwrap());
            }
        }
    }

    let mut files = BTreeMap::new();
    visit(root, root, &mut files);
    files.into_iter().collect()
}

/// The archive's only non-default compilation database. The shared driver
/// supplies the root include path and the ordinary C++20 compile command.
fn disk_views(dir: &Path) -> Option<Views<'static>> {
    const VIEWS: Views<'static> = &[("a.cpp", &["-DHAVE_STAYER"]), ("a.cpp", &[])];
    let cdb = dir.join("cdb.json");
    if !dir.ends_with("move-two-observers-agree") {
        assert!(!cdb.exists(), "{} needs an explicit observer list", dir.display());
        return None;
    }

    let Value::Array(entries) = json::parse(&fs::read(cdb).unwrap()).unwrap() else {
        panic!("expected a compilation database array");
    };
    assert_eq!(entries.len(), VIEWS.len());
    for (entry, &(file, flags)) in entries.iter().zip(VIEWS) {
        let abs = format!("@ROOT@/{file}");
        let command: Vec<_> = ["kiln", "-std=c++20"]
            .into_iter()
            .chain(flags.iter().copied())
            .chain(["-I@ROOT@", "-c", &abs])
            .map(|word| Value::Str(word.to_owned()))
            .collect();
        assert_eq!(entry.get("directory"), Some(&Value::Str("@ROOT@".to_owned())));
        assert_eq!(entry.get("file"), Some(&Value::Str(abs)));
        assert_eq!(entry.get("arguments"), Some(&Value::Array(command)));
    }
    Some(VIEWS)
}

fn disk_policy(dir: &Path) -> String {
    let path = dir.join("policy.txt");
    match fs::read_to_string(&path) {
        Ok(policy) => policy,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => panic!("{}: {e}", path.display()),
    }
}

fn disk_case(name: &str, dir: &Path, policy: &str) -> String {
    let pre = read_pre(&dir.join("pre"));
    let files: Vec<_> = pre.iter().map(|(name, source)| (name.as_str(), source.as_str())).collect();
    observe(&Variant {
        class: "M4-M1b",
        name,
        policy,
        files: &files,
        views: disk_views(dir),
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    })
}

fn owner_variant<'a>(
    name: &'a str,
    policy: &'a str,
    files: &'a [(&'a str, &'a str)],
) -> Variant<'a> {
    Variant {
        class: "embedded-owner",
        name,
        policy,
        files,
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    }
}

#[test]
fn archived_m4_m1b_disk_cases() {
    let fixtures = migrate_fixtures_dir();
    let cases = cases_for_package(&fixtures.join("INDEX.md"), "M4-M1b").unwrap();
    assert_eq!(cases.len(), 28);

    for name in cases {
        let dir = fixtures.join(&name);
        let main_policy = disk_policy(&dir);
        // FR6 used the declaration designator without a signature.
        let policy =
            if name == "move-inline-repeated" { "stay legacy::v1::s\n" } else { &main_policy };
        assert_observation(&name, &disk_case(&name, &dir, policy));
    }
}

#[test]
fn current_inline_policy_spelling_refuses_without_edits() {
    let dir = migrate_fixtures_dir().join("move-inline-repeated");
    let name = "move-inline-repeated-explicit-function";
    assert_observation(name, &disk_case(name, &dir, &disk_policy(&dir)));
}

// WP-194 re-check f P1-1 and R2, as transcribed by main's K2 tests.
const EMBEDDED_HEADER: &str = "#pragma once\nnamespace legacy { inline int m() { return 1; } }\n";
const EMBED: &str =
    "constexpr unsigned char data[] = {\n#embed \"b.h\"\n};\nstatic_assert(sizeof(data) == 63);\n";
const INCLUDER: &str = "#include \"b.h\"\nint use() { return legacy::m(); }\n";

#[test]
fn cross_observer_embed_cures_but_declare_fails_closed() {
    let files = [("b.h", EMBEDDED_HEADER), ("a.cpp", EMBED), ("c.cpp", INCLUDER)];
    let q2g = owner_variant("q2g", "", &files);
    let row = observe_with_declare_failure(
        &q2g,
        &rule(),
        "the run failed: slip declare: Some(3): slip: declare: a.cpp: a declaration lies in ./b.h, which is not an input",
    );
    assert_observation(q2g.name, &row);
}

#[test]
fn embedded_header_and_repeated_macro_owner_cases() {
    const MACRO: &str = "#define BEGIN namespace legacy {\n";
    const TWICE: &str = "#include \"m.h\"\n#include \"m.h\"\nBEGIN constexpr int g() { return 1; } constexpr int h() { return 2; } }\n";

    let one_observer = format!("#include \"b.h\"\n{EMBED}");
    let relative_embed = one_observer.replace("#embed \"b.h\"", "#embed \"./b.h\"");
    let direct = [("b.h", EMBEDDED_HEADER), ("a.cpp", one_observer.as_str())];
    let relative = [("b.h", EMBEDDED_HEADER), ("a.cpp", relative_embed.as_str())];
    let text_only =
        [("b.h", EMBEDDED_HEADER), ("a.cpp", "#include \"b.h\"\n"), ("c.cpp", INCLUDER)];
    let repeated_macro = [("m.h", MACRO), ("a.cpp", TWICE)];
    for variant in [
        owner_variant("q2f", "", &direct),
        owner_variant("r2-all-movers", "", &repeated_macro),
        owner_variant("r2-mixed", "stay legacy::h()\n", &repeated_macro),
        owner_variant("q2f-relative-embed", "", &relative),
        owner_variant("q2g-text-only", "", &text_only),
    ] {
        assert_observation(variant.name, &observe(&variant));
    }
}
