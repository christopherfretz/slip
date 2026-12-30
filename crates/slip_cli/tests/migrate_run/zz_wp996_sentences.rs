//! Probes of WP-996: the ends of programs whose read-only macro text names the
//! namespace that moves, or spells the name of the unit that it writes.
use super::unplanned_reader::{apply, value_of};
use super::wp463_ladders::rows;
use super::*;

const STANDARD: &str = "gnu++23";

/// Exit code, patch, classes of the list items, scratch directory.
fn run(name: &str, header: &str, body: &str) -> (i32, String, Vec<String>, case_scratch::Scratch) {
    let root = test_root(&format!("zz-wp996-{name}"));
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(root.join("dep")).unwrap();
    fs::write(root.join("dep/m.h"), header).unwrap();
    let source =
        format!("#include \"dep/m.h\"\n{body}\nint main() {{ return legacy::run() - 3; }}\n");
    fs::write(src.join("a.cpp"), source).unwrap();
    let db = write_cdb_standard(&src, oracle::oracle().as_command_word(), &["a.cpp"], STANDARD);
    let include = |dir: &Path| format!("\"-I{}\"", dir.display());
    let commands = fs::read_to_string(&db).unwrap().replace(&include(&src), &include(&root));
    fs::write(&db, commands).unwrap();
    fs::write(root.join("policy"), "").unwrap();
    let mut args = os(&["migrate", "run", "-j", "1", "--from", "legacy", "--to", "acme"]);
    args.extend(os(&["--closed-world", "--placement-assumptions", "--judged-control"]));
    args.extend(os(&["--outcome-digest", "only", "--unlisted-readonly"]));
    for (flag, path) in [
        ("--owned", "src"),
        ("--unobserved", "src"),
        ("--relative-to", "src"),
        ("--db", "src/compile_commands.json"),
        ("--policy", "policy"),
        ("--store", "store"),
        ("--summary", "summary.json"),
        ("--patch", "final.patch"),
        ("--vfs", "vfs.json"),
        ("--rounds-dir", "rounds"),
    ] {
        args.extend([flag.into(), root.join(path).into()]);
    }
    let (code, _, _) = run_slip_switched(&args, Some("1"), None);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let mut classes = Vec::new();
    if let Ok(list) = fs::read(root.join("rounds/conflicts.json")) {
        let list = json::parse(&list).unwrap();
        classes =
            rows(&list, "items").iter().map(|i| get_str(i, "class").unwrap().to_owned()).collect();
    }
    (code, patch, classes, root)
}

fn published_and_equal(name: &str, header: &str, body: &str) {
    let (code, patch, classes, root) = run(name, header, body);
    assert_eq!(code, 0, "{classes:?}");
    assert!(patch.contains("acme"), "{patch}");
    fs::create_dir_all(root.join("src/dep")).unwrap();
    fs::copy(root.join("dep/m.h"), root.join("src/dep/m.h")).unwrap();
    assert_eq!(value_of(&root, "src", &["a.cpp"], STANDARD), 0);
    apply(&root);
    assert_eq!(value_of(&root, "src", &["a.cpp"], STANDARD), 0, "{patch}");
}

#[test]
fn zz_a_macro_that_names_an_entity_that_stays_is_published() {
    published_and_equal(
        "names-staying",
        "namespace legacy { inline int vendor(int x) { return x; } }\n\
         #define DEFINE(N) template <class T> int N(T x) { return legacy::vendor(x); }\n",
        "namespace legacy { namespace { DEFINE(identity) } int run() { return identity(3); } }",
    );
}

#[test]
fn zz_a_macro_that_names_a_name_with_another_entity_left_is_a_proof_item() {
    let (code, patch, classes, _root) = run(
        "names-other-left",
        "namespace legacy { inline int helper(long) { return 9; } }\n\
         #define DEFINE(N) int N(int x) { return legacy::helper(x); }\n",
        "namespace legacy { inline int helper(int x) { return x; } namespace { DEFINE(identity) } \
         int run() { return identity(3); } }",
    );
    assert_eq!((code, patch.as_str(), classes), (1, "", vec!["proof".to_owned()]));
}

#[test]
fn zz_a_unit_whose_name_the_macro_spells_is_published_in_a_named_namespace() {
    published_and_equal(
        "spelled-named",
        "#define DEFINE() int fixed(int x) { return x; }\n",
        "namespace legacy { DEFINE() int run() { return fixed(3); } }",
    );
}

#[test]
fn zz_an_unused_unit_whose_name_the_macro_spells_is_a_proof_item() {
    let (code, patch, classes, _root) = run(
        "spelled-unused",
        "#define DEFINE() int fixed(int x) { return x; }\n",
        "namespace legacy { namespace { DEFINE() } int run() { return 3; } }",
    );
    assert_eq!((code, patch.as_str(), classes), (1, "", vec!["proof".to_owned()]));
}
