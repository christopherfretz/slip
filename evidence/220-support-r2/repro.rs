use std::{env, path::Path};

use kiln_driver::{PlacementOptions, placement_admissible_with_options};
use slip_kiln::{ParseOptions, tree::Tree};
use slip_model::Status;

fn run(
    root: &Path,
    label: &str,
    main: &str,
    headers: &[(&str, &str)],
    target: &str,
    needle: &str,
    names: &[&str],
    flags: &[&str],
) {
    let mut files: Vec<_> = headers.iter().map(|&(name, text)| (name, text.as_bytes())).collect();
    files.push(("main.cpp", main.as_bytes()));
    let tree = Tree::new(root, label, &files).unwrap();
    let observer = tree.observer("main.cpp", "c++17", flags);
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
                #[cfg(placement_census)]
                let hazards = kiln_driver::placement_hazards(ast, sm, pp, file, cut, &policy);
                println!(
                    "{label}\t{label_mode}\t{cut}\t{:?}",
                    verdict.as_ref().map(|proof| (
                        &proof.assumed_external_macros,
                        &proof.assumed_observed_arms
                    ))
                );
                #[cfg(placement_census)]
                for h in &hazards.hazards {
                    if h.waived_by.is_empty()
                        || h.chain_opener.as_ref().is_some_and(|site| site.line == 1195)
                    {
                        let site = h
                            .chain_opener
                            .as_ref()
                            .map(|x| (x.file.rsplit('/').next().unwrap_or(&x.file), x.line));
                        println!(
                            "  {:?} {:?} {:?} {site:?} {:?} {:?}",
                            h.rule,
                            h.a5_macros,
                            h.a5_unknown_reason,
                            h.waived_by,
                            h.arms
                                .iter()
                                .map(|a| (&a.condition_text, a.liveness))
                                .collect::<Vec<_>>()
                        );
                    }
                }
            }
            for name in names {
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

const NOINLINE: &str = r#"#if __has_attribute(noinline)
#define LLVM_ATTRIBUTE_NOINLINE __attribute__((noinline))
#elif defined(_MSC_VER)
#define LLVM_ATTRIBUTE_NOINLINE __declspec(noinline)
#else
#define LLVM_ATTRIBUTE_NOINLINE
#endif
LLVM_ATTRIBUTE_NOINLINE inline int uninlined() { return 1; }
"#;
const ATTRIBUTE_WRAPPER: &str = r#"#ifdef __has_attribute
#define HAVE_ATTR(x) __has_attribute(x)
#else
#define HAVE_ATTR(x) 0
#endif
#if HAVE_ATTR(noinline)
#define OTHER_NOINLINE __attribute__((noinline))
#else
#define OTHER_NOINLINE
#endif
OTHER_NOINLINE void other();
"#;
const DATATYPES: &str = r#"#include <stdint.h>
#ifdef _AIX
#undef INT64_MAX
#undef INT64_MIN
#endif
#ifndef INT64_MAX
#define INT64_MAX 9223372036854775807LL
#endif
#ifndef INT64_MIN
#define INT64_MIN ((-INT64_MAX)-1)
#endif
"#;
const AARCH: &str = r#"#ifndef ARM_PROCESSOR_FAMILY
#define ARM_PROCESSOR_FAMILY(ENUM)
#endif
ARM_PROCESSOR_FAMILY(CortexA55)
#undef ARM_PROCESSOR_FAMILY
"#;

const CUT: &str = "namespace legacy {\nint moved();\n}\n";

fn main() {
    let mut args = env::args_os().skip(1);
    let root = args.next().expect("fixture root");
    let root = Path::new(&root);
    let includes: Vec<_> = args.map(|arg| format!("-I{}", Path::new(&arg).display())).collect();

    for (label, replacement) in
        [("noinline-declspec", "__declspec(noinline)"), ("noinline-blank-declspec", "")]
    {
        let header = NOINLINE.replace("__declspec(noinline)", replacement) + ATTRIBUTE_WRAPPER;
        run(
            root,
            label,
            &format!("#include \"dep.h\"\n{CUT}"),
            &[("dep.h", &header)],
            "main.cpp",
            "int moved()",
            &["LLVM_ATTRIBUTE_NOINLINE", "noinline"],
            &[],
        );
    }

    for (label, defs) in [
        ("datatypes-aix-undef", DATATYPES.to_owned()),
        ("datatypes-no-undef", DATATYPES.replace("#undef INT64_MAX\n#undef INT64_MIN\n", "")),
    ] {
        let source = format!("#include \"dep.h\"\nconstexpr auto limit = INT64_MIN;\n{CUT}");
        run(
            root,
            label,
            &source,
            &[("dep.h", &defs)],
            "main.cpp",
            "int moved()",
            &["INT64_MAX", "INT64_MIN"],
            &[],
        );
    }

    let source = format!(
        "#include \"arm.inc\"\nenum Kind {{\n#define ARM_PROCESSOR_FAMILY(ENUM) ENUM,\n#include \"arm.inc\"\n}};\n{CUT}"
    );
    run(
        root,
        "aarch-default-before-enum",
        &source,
        &[("arm.inc", AARCH)],
        "main.cpp",
        "int moved()",
        &["ARM_PROCESSOR_FAMILY"],
        &[],
    );

    let target =
        "#ifndef TARGET_H\n#define TARGET_H\nnamespace legacy {\nint moved();\n}\n#endif\n";
    for (label, top) in [
        (
            "rule-e-guard-repeat",
            "#if !DISABLE_LLVM_SUPPORT\n#include \"raw.h\"\n#include \"target.h\"\n#endif\n",
        ),
        ("rule-e-no-repeat", "#if !DISABLE_LLVM_SUPPORT\n#include \"raw.h\"\n#endif\n"),
    ] {
        run(
            root,
            label,
            "#include \"top.h\"\n",
            &[("target.h", target), ("raw.h", "#include \"target.h\"\n"), ("top.h", top)],
            "target.h",
            "int moved()",
            &[],
            &[],
        );
    }

    if !includes.is_empty() {
        let mut flags: Vec<_> = includes.iter().map(String::as_str).collect();
        flags.push("-DNDEBUG");
        let source = format!("#include \"gtest/internal/gtest-port.h\"\n{CUT}");
        run(
            root,
            "gtest-port-only",
            &source,
            &[],
            "main.cpp",
            "int moved()",
            &["GTEST_API_", "visibility"],
            &flags,
        );
    }
}
