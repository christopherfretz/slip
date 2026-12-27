//! Review probes of WP-819. Each passes at 0fb9eff0 and fails under one
//! one-line break that the nine tests of `reach_holds.rs` let pass.
use super::*;

/// A run with the variable set to `value`; `judged` adds `--judged-control`.
fn raw(
    tag: &str,
    files: &[(&str, &str)],
    policy: &str,
    value: &str,
    judged: bool,
) -> (Option<i32>, String, PathBuf, case_scratch::Scratch) {
    let root = test_root(&format!("reach-zz-{tag}"));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let units = units(files);
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &units, "c++20");
    fs::write(root.join("policy"), policy).unwrap();
    let mut command = proc::program(slip_bin());
    command.args([
        "migrate",
        "run",
        "--from",
        "llvm",
        "--to",
        "mason",
        "-j",
        "1",
        "--closed-world",
    ]);
    if judged {
        command.args(["--judged-control", "--judge-rounds", "40"]);
    }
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
    command.env("SLIP_HARNESS", "1").env(SWITCH, value);
    let out = command.output().unwrap();
    let said =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    let summary = root.join("summary.json");
    (out.status.code(), said, summary, root)
}

fn census(path: &Path) -> Value {
    let summary = json::parse(&fs::read(path).unwrap()).unwrap();
    get_field(&summary, "stayer_census").unwrap().clone()
}

fn cause_of(census: &Value, unit: &str) -> Option<String> {
    let row = rows(census, "rows").iter().find(|r| name(r) == unit)?;
    get_str(row, "cause").map(str::to_owned)
}

const SZ_B: &str = "#include \"num.h\"
#include \"dep/size.h\"
namespace llvm { int sz(int x) { return x + SIZE() - 4; } }
int b() { return llvm::Num(-llvm::Num(3)).get() + llvm::other(1) + llvm::sz(0); }
";

/// Held before the first plan AND a later judged stay: the first hold is kept.
#[test]
fn zz_a_hold_before_the_first_plan_is_kept_in_the_next_plan() {
    let files =
        [("dep/size.h", SIZE), ("num.h", NUM), ("a.cpp", NUM_A), ("b.cpp", SZ_B), ("c.cpp", NUM_C)];
    let (code, said, summary, _root) = raw("kept", &files, STAY_HASH, "1", true);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(get_u64(&census(&summary), "movers"), Some(1), "{said}");
}

#[test]
fn zz_the_census_says_reach_for_a_hold_before_the_first_plan() {
    let files = [("num.h", NUM), ("a.cpp", NUM_A), ("b.cpp", NUM_B), ("c.cpp", NUM_C)];
    let (code, said, summary, _root) = raw("plan-cause", &files, STAY_HASH, "1", true);
    assert_eq!(code, Some(0), "{said}");
    let census = census(&summary);
    assert_eq!(cause_of(&census, MINUS).as_deref(), Some("reach"), "{census:?}");
    assert_eq!(
        get_u64(get_field(&census, "pinned_by_class").unwrap(), "reach"),
        Some(1),
        "{census:?}"
    );
}

#[test]
fn zz_the_census_says_reach_for_a_hold_of_a_judged_stay() {
    let h = "#pragma once
namespace mason { struct Num { int w; }; }
namespace llvm {
struct Num { int v = 4; };
inline int twice(const Num &n) { return n.v * 2; }
inline int other(int x) { return x + 1; }
}
";
    let m = "#include \"h.h\"
int main() { llvm::Num n; return twice(n) == 8 && llvm::other(1) == 2 ? 0 : 1; }
";
    let (code, said, summary, _root) =
        raw("stay-cause", &[("h.h", h), ("m.cpp", m)], "", "1", true);
    assert_eq!(code, Some(0), "{said}");
    let census = census(&summary);
    assert_eq!(
        cause_of(&census, "llvm::twice(const llvm::Num &)").as_deref(),
        Some("reach"),
        "{census:?}"
    );
}

#[test]
fn zz_the_text_still_names_the_first_rejection() {
    let h = "#pragma once
namespace llvm {
class Big { public: int v; };
inline int pick(const Big &b) { return b.v; }
}
";
    let m = "#include \"num.h\"
int main() { llvm::Big b{0}; return pick(b); }
";
    let policy = "stay llvm::pick(const llvm::Big &)\n";
    let (code, said, _summary, _root) =
        raw("text", &[("num.h", h), ("m.cpp", m)], policy, "1", true);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("first rejected"), "{said}");
}

#[test]
fn zz_without_judged_control_the_switch_does_not_stop_the_run() {
    let files = [("num.h", NUM), ("a.cpp", NUM_A), ("b.cpp", NUM_B), ("c.cpp", NUM_C)];
    let (code, said, _summary, _root) = raw("plain", &files, STAY_HASH, "1", false);
    assert_eq!(code, Some(0), "{said}");
}

#[test]
fn zz_another_value_of_the_variable_is_off() {
    let files = [("num.h", NUM), ("a.cpp", NUM_A), ("b.cpp", NUM_B), ("c.cpp", NUM_C)];
    let (code, said, summary, _root) = raw("false", &files, STAY_HASH, "false", true);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(get_u64(&census(&summary), "movers"), Some(0), "{said}");
}
