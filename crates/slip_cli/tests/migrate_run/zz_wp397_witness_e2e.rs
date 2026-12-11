//! Review probe (WP-397): the harness binds a witness with the real
//! `slip units --plan <summary plan> --store <run store> --fields --name <w>`
//! and looks its unit ids up in the summary's `sides`. Only a stand-in
//! `slip units` is tested in xtask. This runs the real one on a real run.
use super::*;
use std::collections::BTreeSet;

fn units_named(root: &Path, summary: &Value, name: &str) -> BTreeSet<String> {
    let plan = get_str(summary, "plan").unwrap().to_owned();
    let out = proc::program(env!("CARGO_BIN_EXE_slip"))
        .args(os(&["units", "--plan", &plan, "--store"]))
        .arg(root.join("store"))
        .args(os(&["--fields", "--name", name]))
        .output()
        .unwrap();
    let so = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "units {name}: {so} {}", String::from_utf8_lossy(&out.stderr));
    so.lines()
        .filter(|l| !l.is_empty())
        .map(|l| l.split('\t').next().unwrap().to_owned())
        .filter(|id| id != "-")
        .collect()
}

fn id_set(v: &Value, key: &str) -> BTreeSet<String> {
    match get_field(v, key) {
        Some(Value::Array(xs)) => xs.iter().map(|x| x.as_str().unwrap().to_owned()).collect(),
        other => panic!("{key}: {other:?}"),
    }
}

/// Every policy entry's target, given to the real `slip units --name` on the
/// run's own plan and store, binds exactly the units the fold bound it to,
/// and each lands on the side the summary reports.
#[test]
fn zz_wp397_real_units_name_binds_as_the_fold_and_lands_in_sides() {
    let root = test_root("zz-wp397-e2e");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(
        src.join("h.h"),
        "#pragma once\nnamespace legacy {\n int only();\n template <class T> int t(T);\n \
         template <> inline int t<char>(char) { return 1; }\n inline int s() { return 0; }\n \
         inline int m() { return 2; }\n static inline int loc() { return 7; }\n}\n",
    )
    .unwrap();
    fs::write(
        src.join("other.h"),
        "#pragma once\n#define OPEN_LEGACY namespace legacy {\nOPEN_LEGACY\n\
         inline int formatv() { return 0; }\n}\n",
    )
    .unwrap();
    fs::write(
        src.join("a.cpp"),
        "#include \"h.h\"\n#include \"other.h\"\nint u() { return legacy::only() + legacy::t('c') + \
         legacy::s() + legacy::m() + legacy::formatv() + legacy::loc(); }\n",
    )
    .unwrap();
    fs::write(src.join("b.cpp"), "#include \"h.h\"\nint v() { return legacy::loc() + legacy::m(); }\n")
        .unwrap();
    let policy = "stay legacy::s()\nmoves legacy::only()\nmoves legacy::t<char>(char)\n\
                  moves legacy::formatv()\n";
    let summary = run_migrate(&root, &src, &["a.cpp", "b.cpp"], Some(policy), None);
    let sides = get_field(&summary, "sides").unwrap();
    let (movers, stayers) = (id_set(sides, "movers"), id_set(sides, "stayers"));
    let Some(Value::Array(entries)) = get_field(&summary, "policy") else { panic!() };
    // The fixture's entries bind by label (`legacy::s()`); a registry witness is a
    // designator name (`legacy::s`), which `slip units --name` looks up whole.
    for e in entries {
        let entry = get_str(e, "entry").unwrap();
        let target = entry.split_once(' ').unwrap().1;
        let Some(name) = target.strip_suffix("()") else { continue };
        let bound = id_set(e, "bound");
        let got = units_named(&root, &summary, name);
        assert_eq!(got, bound, "{entry}: slip units --name {name} vs the fold's binding");
    }
    // Sides the run reports for each name (what a registry witness would check).
    let side = |id: &String| {
        if movers.contains(id) {
            "mover"
        } else if stayers.contains(id) {
            "stayer"
        } else {
            "outside"
        }
    };
    let mut seen = Vec::new();
    for name in ["legacy::s", "legacy::m", "legacy::only", "legacy::formatv", "legacy::loc", "legacy::t"] {
        let ids = units_named(&root, &summary, name);
        assert!(!ids.is_empty(), "{name} binds nothing");
        let mut sides: Vec<&str> = ids.iter().map(side).collect();
        sides.dedup();
        seen.push((name, sides));
    }
    eprintln!("sides: {seen:?}");
    let want = [
        ("legacy::s", vec!["stayer"]),
        ("legacy::m", vec!["mover"]),
        ("legacy::only", vec!["mover"]),
        ("legacy::formatv", vec!["stayer"]),
        ("legacy::loc", vec!["mover"]),
        ("legacy::t", vec!["stayer"]),
    ];
    assert_eq!(seen, want);
}
