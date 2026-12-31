//! The 28 M4-M1b INDEX cases from archived WP-194, plus its embedded-owner
//! witnesses. The launcher runs the current CLI verifier on each cured image.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use slip_kiln::tree::Tree;
use slip_model::json::{self, Value};

use crate::common::migrate_driver::{cases_for_package, migrate_fixtures_dir};
use crate::common::oracle::oracle;
use crate::common::proc;
use crate::common::verify_cli::{Image, Outcome, verify_image};
use crate::wraps_driver::{Variant, Views, case_scratch, observe};

// Each row pins the planner rounds, image bytes, and available compiler and verifier outcomes.
// `move-two-observers-agree` wraps in round 1: view `[]` skips `#ifdef HAVE_STAYER`
// holding the plain function definition `constexpr int s() { return 2; }`, and Kiln
// WP-5400 (Kiln -1883) certifies such arms, so H2 admits the cut after `#endif`
// without A6. From Kiln 833461032d until then, Kiln WP-5350's `DeclarationBraces`
// check refused that cut and the row was `refuse-cure`.
// `hazard-11-inline-anon-extern-c` was `wrap` and not verified until WP-1075: a dependency
// declares the C function first, and the file's declaration moves with its opening.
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

// The cure keeps `m` where it is, so both observers read the same bytes before
// and after. Until WP-242 `slip declare` stopped here: the table of read-only
// files asked for the path of every buffer, and Kiln only identifies the file
// of an `#embed`.
#[test]
fn cross_observer_embed_cures_and_the_unedited_image_is_verified() {
    let files = [("b.h", EMBEDDED_HEADER), ("a.cpp", EMBED), ("c.cpp", INCLUDER)];
    let q2g = owner_variant("q2g", "", &files);
    assert_observation(q2g.name, &observe(&q2g));
}

const DATA: &str = "constexpr unsigned char data[] = {\n#embed \"b.h\"\n};\n";
const PICK: &str = "template <int N> struct tag {};\nint pick(tag<108>) { return 7; }\n\
                    template <int N> int pick(tag<N>) { return 44; }\n";

/// The exit code of the program in `root`, by clang. g++ 14 has no `#embed`.
fn exit_code(root: &Path, mains: &[&str], std: &str) -> i32 {
    let run = |mut c: std::process::Command| {
        let out = c.current_dir(root).output().unwrap();
        assert!(out.status.success(), "{std}: {}", String::from_utf8_lossy(&out.stderr));
    };
    let mut link = oracle().link();
    for main in mains {
        let mut c = oracle().compile();
        c.args([&format!("-std={std}"), "-w", "-I.", "-Idep", "-c", main, "-o"]);
        c.arg(format!("{main}.o"));
        run(c);
        link.arg(format!("{main}.o"));
    }
    link.args(["-o", "program"]);
    run(link);
    proc::program(root.join("program")).status().unwrap().code().unwrap()
}

/// `legacy` renamed in every file: the exit codes before and after, and what
/// verify says of the image.
fn renamed_everywhere(files: &[(&str, &str)], std: &str) -> ((i32, i32), Outcome) {
    let scratch = case_scratch("embed-renamed");
    let post: Vec<_> = files.iter().map(|(n, t)| (*n, t.replace("legacy", "acme"))).collect();
    let pre: Vec<_> = files.iter().map(|(n, t)| (*n, t.as_bytes())).collect();
    let post: Vec<_> = post.iter().map(|(n, t)| (*n, t.as_bytes())).collect();
    let pre = Tree::new(scratch.path(), "pre", &pre).unwrap();
    let post = Tree::new(scratch.path(), "post", &post).unwrap();
    let values = [&pre, &post].map(|tree| exit_code(tree.root(), &["a.cpp", "c.cpp"], std));
    let image = Image {
        pre: pre.root(),
        post: post.root(),
        observers: &[("a.cpp", &[]), ("c.cpp", &[])],
        declared: "relocate legacy => :: acme\n",
        kept_keys: &[],
        stays: &[],
        std,
    };
    ((values[0], values[1]), verify_image(&scratch.path().join("proof"), &image))
}

// The wrong twin of `q2g`: the header does change, `c.cpp` follows it, and the
// file that only embeds it computes another value (byte 23 of `b.h` is the `l`
// of `legacy`).
#[test]
fn a_changed_header_is_not_verified_for_the_file_that_embeds_it() {
    let one = "#embed \"b.h\" limit(1) clang::offset(23)";
    let selects = format!("{DATA}{PICK}int main() {{ return pick(tag<data[23]>{{}}); }}\n");
    let argument = format!("{PICK}int main() {{ return pick(tag<\n{one}\n>{{}}); }}\n");
    let computes = format!("{DATA}int main() {{ return data[23] == 'l' ? 7 : 44; }}\n");
    let template = format!(
        "template <class T> int h() {{\nstatic {DATA}return data[23] == 'l' ? 7 : 44; }}\n\
         int main() {{ return h<int>(); }}\n"
    );
    let moves = format!(
        "{DATA}namespace legacy {{ inline int f() {{ return data[23] == 'l' ? 7 : 44; }} }}\n\
         int main() {{ return legacy::f(); }}\n"
    );
    let dep_h = "#pragma once\nconstexpr unsigned char data[] = {\n#embed \"../b.h\"\n};\n";
    let read_only = "#include \"dep/dep.h\"\nint main() { return data[23] == 'l' ? 7 : 44; }\n";
    let base = [("b.h", EMBEDDED_HEADER), ("c.cpp", INCLUDER), ("dep/dep.h", dep_h)];
    for std in ["c++17", "c++23"] {
        for main in [&selects, &argument, &computes, &template, &moves, read_only] {
            let files: Vec<_> = base.into_iter().chain([("a.cpp", main)]).collect();
            let (values, outcome) = renamed_everywhere(&files, std);
            assert_eq!(values, (7, 44), "{std}: {main}");
            let Outcome::Rejected(rejection) = outcome else {
                panic!("{std}: {outcome:?}\n{main}");
            };
            let lines = rejection.lines.join("\n");
            // `a.cpp` alone; `c.cpp` follows the rename.
            assert!(lines.contains("observers verified=1 mismatch=1\n"), "{std}: {lines}\n{main}");
            assert!(lines.contains("verdict not_verified"), "{std}: {lines}\n{main}");
        }
        // The right program: the bytes embedded do not reach the change.
        let main = "constexpr unsigned char data[] = {\n#embed \"b.h\" limit(12)\n};\n\
                    int main() { return sizeof(data) == 12 && data[0] == '#' ? 7 : 44; }\n";
        let files: Vec<_> = base.into_iter().chain([("a.cpp", main)]).collect();
        assert_eq!(renamed_everywhere(&files, std), ((7, 7), Outcome::Verified), "{std}");
    }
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
