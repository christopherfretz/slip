use std::{env, path::Path};

use kiln_driver::{PlacementOptions, placement_admissible_with_options, placement_hazards};
use slip_kiln::{ParseOptions, tree::Tree};
use slip_model::Status;

const PATH_PREFIX: &str = r#"#include "path_limits.h"
#if !defined(PATH_MAX)
#if defined(__GNU__)
#define PATH_MAX 4096
#elif defined(__MVS__)
"#;
const PATH_SUFFIX: &str = r#"
#endif
#endif
static int arr[PATH_MAX];
namespace legacy {
int moved();
}
"#;
const PROGRAM: &str = r#"#include "resource.h"
static int memory_limit() {
#ifdef RLIMIT_RSS
return RLIMIT_RSS;
#else
return 0;
#endif
}
namespace legacy {
int moved();
}
"#;

fn run(root: &Path, name: &str, files: &[(&str, &str)], target: &str, names: &[&str]) {
    let files: Vec<_> = files.iter().map(|&(path, text)| (path, text.as_bytes())).collect();
    let tree = Tree::new(root, name, &files).unwrap();
    let observer = tree.observer("main.cpp", "c++17", &[]);
    let mut options = ParseOptions::default();
    options.pp_record = true;
    options.resolve_skipped_includes = true;
    options.written = true;
    let (shard, answer) = tree
        .parse(&observer, &options, |unit| {
            let ast = unit.ast();
            let sm = unit.sm();
            let pp = unit.pp_record().unwrap();
            let file = sm.file_ids().find(|&file| sm.file_name(file).ends_with(target)).unwrap();
            let cut = u32::try_from(sm.text(file).find("int moved();").unwrap()).unwrap();

            println!("{name} {target}@{cut}");
            for (mode, policy) in [
                ("strict", PlacementOptions::off()),
                ("a6", PlacementOptions::off().with_a6_observed_configurations(true)),
                (
                    "discover",
                    PlacementOptions::with_a5_discover_all().with_a6_observed_configurations(true),
                ),
                (
                    "allowlist-probe",
                    PlacementOptions::with_a5_allowlist(names.iter().copied().map(str::to_owned))
                        .with_a6_observed_configurations(true),
                ),
            ] {
                let verdict = placement_admissible_with_options(ast, sm, pp, file, cut, &policy);
                println!(
                    "  {mode} {:?}",
                    verdict.as_ref().map(|proof| {
                        (&proof.assumed_external_macros, &proof.assumed_observed_arms)
                    })
                );
                let report = placement_hazards(ast, sm, pp, file, cut, &policy);
                for hazard in report.hazards.iter().filter(|hazard| hazard.waived_by.is_empty()) {
                    let arms: Vec<_> =
                        hazard.arms.iter().map(|arm| (&arm.condition_text, arm.liveness)).collect();
                    println!(
                        "    {:?} {:?} {:?} arms={arms:?} receipt={:?}",
                        hazard.rule, hazard.a5_macros, hazard.a5_unknown_reason, hazard.a6_receipt
                    );
                }
            }
            for &macro_name in names {
                println!(
                    "  neutrality {macro_name} {:?}",
                    unit.external_macro_neutrality_with_a6(macro_name).verdict
                );
            }
        })
        .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    assert!(answer.is_some());
}

fn main() {
    let root = env::args_os().nth(1).expect("fixture root");
    let root = Path::new(&root);
    for (name, replacement, definitions) in [
        ("path-skipped-alias", "_XOPEN_PATH_MAX", "#define PATH_MAX 4096\n"),
        (
            "path-skipped-numeric-alias",
            "_XOPEN_PATH_MAX",
            "#define PATH_MAX 4096\n#define _XOPEN_PATH_MAX 1024\n",
        ),
        ("path-skipped-literal", "1024", "#define PATH_MAX 4096\n"),
    ] {
        let path = format!("{PATH_PREFIX}#define PATH_MAX {replacement}{PATH_SUFFIX}");
        run(
            root,
            name,
            &[
                ("main.cpp", "#include \"path.inc\"\n"),
                ("path_limits.h", definitions),
                ("path.inc", &path),
            ],
            "path.inc",
            &["PATH_MAX", "_XOPEN_PATH_MAX"],
        );
    }

    for (name, resource) in [
        ("program-glibc", "#include <sys/resource.h>\n"),
        ("program-enum-alias", "enum { __RLIMIT_RSS = 5 };\n#define RLIMIT_RSS __RLIMIT_RSS\n"),
        ("program-literal", "#define RLIMIT_RSS 5\n"),
    ] {
        run(
            root,
            name,
            &[
                ("main.cpp", "#include \"program.inc\"\n"),
                ("resource.h", resource),
                ("program.inc", PROGRAM),
            ],
            "program.inc",
            &["RLIMIT_RSS", "__RLIMIT_RSS"],
        );
    }
}
