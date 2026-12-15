use std::{env, path::Path};

use kiln_driver::{PlacementOptions, placement_admissible_with_options, placement_hazards};
use slip_kiln::{ParseOptions, tree::Tree};
use slip_model::Status;

const WINDOWS_EXPORT: &str = r#"#ifndef API
#ifdef _MSC_VER
#if LINK_SHARED
#define API __declspec(dllimport)
#elif CREATE_SHARED
#define API __declspec(dllexport)
#endif
#elif __has_attribute(visibility)
#define API __attribute__((visibility("default")))
#endif
#endif
#ifndef API
#define API
#endif
"#;
const FORMAT: &str = "#ifdef __has_attribute\n#define HAS_ATTR(x) __has_attribute(x)\n#else\n#define HAS_ATTR(x) 0\n#endif\n#if HAS_ATTR(format) && defined(__MINGW_PRINTF_FORMAT)\n#define P(S,F) __attribute__((format(__MINGW_PRINTF_FORMAT,S,F)))\n#elif HAS_ATTR(format)\n#define P(S,F) __attribute__((format(printf,S,F)))\n#else\n#define P(S,F)\n#endif\n";
const PASTE: &str = "#if !defined(LOG)\n#define LOG(severity) sink(GTEST_##severity)\n#endif\n";
const CUT_HEADER: &str =
    "#ifndef TARGET_H\n#define TARGET_H\nnamespace legacy {\nint moved();\n}\n#endif\n";
const RAW_HEADER: &str = "#ifndef RAW_H\n#define RAW_H\n#include \"target.h\"\nnamespace legacy {\nint raw();\n}\n#endif\n";
const TOP_HEADER: &str = "#ifndef TOP_H\n#define TOP_H\n#if !DISABLE_LLVM_SUPPORT\n#include \"raw.h\"\n#include \"target.h\"\n#endif\n#endif\n";

fn run(root: &Path, label: &str, main: &str, headers: &[(&str, &str)], target: &str, needle: &str) {
    let mut files: Vec<_> = headers.iter().map(|&(name, text)| (name, text.as_bytes())).collect();
    files.push(("main.cpp", main.as_bytes()));
    let tree = Tree::new(root, label, &files).unwrap();
    let observer = tree.observer("main.cpp", "c++17", &[]);
    let mut options = ParseOptions::default();
    options.pp_record = true;
    options.written = true;
    options.resolve_skipped_includes = true;
    let (shard, result) = tree
        .parse(&observer, &options, |unit| {
            let ast = unit.ast();
            let sm = unit.sm();
            let pp = unit.pp_record().unwrap();
            let file = sm.file_ids().find(|&file| sm.file_name(file).ends_with(target)).unwrap();
            let cut = u32::try_from(sm.text(file).find(needle).unwrap()).unwrap();
            let mut names = vec!["visibility", "format", "__MINGW_PRINTF_FORMAT"];
            names.extend(["LINK_SHARED", "CREATE_SHARED"]);
            for (label_mode, policy) in [
                ("strict", PlacementOptions::off()),
                ("a6", PlacementOptions::off().with_a6_observed_configurations(true)),
                (
                    "discover",
                    PlacementOptions::with_a5_discover_all().with_a6_observed_configurations(true),
                ),
                (
                    "known",
                    PlacementOptions::with_a5_allowlist(names.iter().copied().map(str::to_owned))
                        .with_a6_observed_configurations(true),
                ),
            ] {
                let verdict = placement_admissible_with_options(ast, sm, pp, file, cut, &policy);
                let hazards = placement_hazards(ast, sm, pp, file, cut, &policy);
                println!(
                    "{label}\t{label_mode}\t{cut}\t{:?}",
                    verdict.as_ref().map(|proof| (
                        &proof.assumed_external_macros,
                        &proof.assumed_observed_arms
                    ))
                );
                for h in &hazards.hazards {
                    if h.waived_by.is_empty() {
                        println!("  {h}");
                    }
                }
            }
            for name in ["API", "LOG", "format", "LINK_SHARED", "CREATE_SHARED"] {
                println!(
                    "{label} neutrality {name} {:?}",
                    unit.external_macro_neutrality_with_a6(name).verdict
                );
            }
        })
        .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    assert!(result.is_some());
}

fn main() {
    let root = env::args().nth(1).unwrap();
    let path = Path::new(&root);
    let headers = [("target.h", CUT_HEADER), ("raw.h", RAW_HEADER), ("top.h", TOP_HEADER)];
    run(
        path,
        "rule-e-conditional-then-guard",
        "#include \"top.h\"\n",
        &headers,
        "target.h",
        "int moved()",
    );
    run(
        path,
        "rule-e-target-repeat",
        "#include \"top.h\"\n#include \"target.h\"\n",
        &headers,
        "target.h",
        "int moved()",
    );
    run(
        path,
        "rule-e-parent-repeat",
        "#include \"top.h\"\n#include \"raw.h\"\n",
        &headers,
        "target.h",
        "int moved()",
    );
    for (label, top) in [
        ("rule-e-no-competitor", "#if !DISABLE_LLVM_SUPPORT\n#include \"raw.h\"\n#endif\n"),
        ("rule-e-unconditional", "#include \"raw.h\"\n#include \"target.h\"\n"),
        (
            "rule-e-explicit-else",
            "#if !DISABLE_LLVM_SUPPORT\n#include \"raw.h\"\n#include \"target.h\"\n#else\n#endif\n",
        ),
        (
            "rule-e-ifdef",
            "#ifndef DISABLE_LLVM_SUPPORT\n#include \"raw.h\"\n#include \"target.h\"\n#endif\n",
        ),
    ] {
        run(
            path,
            label,
            "#include \"top.h\"\n",
            &[("target.h", CUT_HEADER), ("raw.h", RAW_HEADER), ("top.h", top)],
            "target.h",
            "int moved()",
        );
    }
    for (label, prefix, after) in [
        ("gtest-export", WINDOWS_EXPORT, "API int annotate();"),
        ("gtest-format", FORMAT, "P(1,2) int annotate(const char *, ...);"),
        (
            "gtest-log",
            PASTE,
            "enum { GTEST_Info }; inline int sink(int s) { return s; } inline int log() { return LOG(Info); }",
        ),
    ] {
        let header = format!("#ifndef DEP_H\n#define DEP_H\n{prefix}\n{after}\n#endif\n");
        run(
            path,
            label,
            "#include \"dep.h\"\nnamespace legacy {\nint moved();\n}\n",
            &[("dep.h", &header)],
            "main.cpp",
            "int moved()",
        );
    }
}
