//! Probe for WP-897 §5: a body in a header that a second unit includes and never
//! expands. Before the empty operand was a landing, the body was refused in the
//! plan and the second unit's names moved. The assertions state what happens now.
use super::wp636_stays::same_value;
use super::*;

const MAIN: &str = "#include \"dep/lib.h\"
#include \"keys.h\"
namespace app {
namespace tok { enum Kind { kw_a, kw_b, kw_ = 0 }; }
struct Table { int n = 0; void add(tok::Kind k) { n += k; } int fill(); };
inline int other() { return 0; }
}
int app::Table::fill() {
  KEY(a, 1) KEY(b, 1) KEY(, 1) KEY(b)
  return n - 1; }
int extra();
int main() { return app::Table().fill() + app::other() + extra(); }
";
const KEYS: &str =
    "#pragma once\n#define KEY(NAME, ...) __VA_OPT__(add(tok::kw_ ## NAME);) add(tok::kw_a);\n";
const EXTRA: &str = "#include \"keys.h\"
namespace app { struct Engine { int v = 0; }; int run(Engine e) { return e.v; } }
int extra() { return app::run(app::Engine()); }
";

fn run(tag: &str, free: bool, standard: &str) -> (String, String) {
    let root = test_root(&format!("zz-bystander-{tag}-{standard}"));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    let mut files = vec![
        ("dep/lib.h", "namespace lib { namespace tok { struct Present {}; } }\n"),
        ("keys.h", KEYS),
        ("main.cpp", MAIN),
        ("extra.cpp", EXTRA),
    ];
    if free {
        files.push((
            "free.h",
            "#pragma once\nnamespace app { struct Free { int v = 0; }; int free_one(Free); }\n",
        ));
        files
            .push(("free.cpp", "#include \"free.h\"\nint app::free_one(Free f) { return f.v; }\n"));
    }
    for (path, text) in &files {
        fs::write(src.join(path), text).unwrap();
    }
    let units: Vec<_> = files.iter().map(|f| f.0).filter(|f| f.contains(".cpp")).collect();
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &units, standard);
    fs::write(root.join("policy"), "stay app::tok::Kind\n").unwrap();
    let mut command = proc::program(slip_bin());
    command.args(["migrate", "run", "--from", "app", "--to", "lib", "-j", "1"]);
    command.args(["--closed-world", "--judged-control", "--judge-rounds", "40"]);
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
        ("--policy", root.join("policy")),
        ("--store", root.join("store")),
        ("--summary", root.join("summary.json")),
        ("--relative-to", src),
        ("--patch", root.join("final.patch")),
    ] {
        command.arg(flag).arg(path);
    }
    command.env("SLIP_HARNESS", "1").env_remove("SLIP_REQUAL_CENSUS");
    let out = command.output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    same_value(standard, &root, &summary, 0);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    (get_str(&summary, "stop_reason").unwrap().to_owned(), patch)
}

/// With `free.h` / `free.cpp` they move and the second unit does not.
#[test]
fn zz_wp897_a_reader_that_never_expands_the_body_stays_too() {
    for standard in ["c++17", "c++23"] {
        let (stop, patch) = run("free", true, standard);
        assert_eq!(stop, "refusal_free");
        assert!(patch.contains("free.h") && !patch.contains("extra.cpp"), "{patch}");
    }
}

/// Without them nothing is left, and the run publishes nothing.
#[test]
fn zz_wp897_a_reader_that_never_expands_the_body_leaves_nothing() {
    for standard in ["c++17", "c++23"] {
        let (stop, patch) = run("only", false, standard);
        assert_eq!((stop.as_str(), patch.as_str()), ("base_verified", ""));
    }
}
