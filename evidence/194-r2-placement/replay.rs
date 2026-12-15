use kiln_driver::{PlacementOptions, placement_admissible_with_options, placement_hazards};
use slip_kiln::{ParseOptions, tree::Tree};
use std::{env, path::Path};

const W1: &str = "namespace legacy {\nint s() { return 0; }\n#ifdef A\nint ma() { return 1; }\n#endif\n#ifdef B\nint mb() { return 2; }\n#endif\n}\n";
const B1: &str = "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n#ifdef A\n#define MAYBE inline int s2() { return 2; }\n#else\n#define MAYBE\n#endif\nBEGIN_NS\ninline int s1() { return 1; }\nMAYBE\ninline int s3() { return 3; }\nEND_NS\nBEGIN_NS\ninline int m() { return 0; }\nEND_NS\n";
const K1C: &str = "#pragma once\n#ifdef A\n#define TWO inline int m2() { return 2; } inline int s() { return 3; }\n#else\n#define TWO inline int m2() { return 2; }\n#endif\nnamespace legacy {\ninline int m() { return 1; }\nTWO\ninline int n() { return 4; }\n}\n";
const P24B: &str = "#pragma once\n#ifdef A\n#define MAYBE inline int s2() { return 2; }\n#else\n#define MAYBE\n#endif\nnamespace legacy {\ninline int m0() { return 0; }\ninline int s1() { return 1; }\nMAYBE\ninline int s3() { return 3; }\ninline int m() { return 0; }\n}\n";
const Q2D: &str = "#pragma once\n#define CAT(a, b) a##b\n#define BEGIN_NS CAT(name, space) legacy {\nBEGIN_NS\ninline int s() { return 0; }\ninline int m() { return 0; }\n}\nBEGIN_NS\ninline int s2() { return 0; }\n}\n";

fn run(
    root: &Path,
    name: &str,
    files: &[(&str, &str)],
    target: &str,
    flags: &[&str],
    cuts: &[&str],
) {
    let files: Vec<_> = files.iter().map(|&(name, text)| (name, text.as_bytes())).collect();
    let tree = Tree::new(root, name, &files).unwrap();
    let observer = tree.observer("main.cpp", "c++17", flags);
    let mut options = ParseOptions::default();
    options.pp_record = true;
    options.written = true;
    options.resolve_skipped_includes = true;
    let (shard, out) = tree
        .parse(&observer, &options, |unit| {
            let ast = unit.ast();
            let sm = unit.sm();
            let pp = unit.pp_record().unwrap();
            let f = sm.file_ids().find(|&id| sm.file_name(id).ends_with(target)).unwrap();
            for &marker in cuts {
                let at = sm.text(f).find(marker).unwrap() as u32;
                for (mode, options) in [
                    ("strict", PlacementOptions::off()),
                    ("a6", PlacementOptions::off().with_a6_observed_configurations(true)),
                ] {
                    let verdict = placement_admissible_with_options(ast, sm, pp, f, at, &options);
                    let hazards = placement_hazards(ast, sm, pp, f, at, &options);
                    println!(
                        "{name}\t{mode}\t{marker:?}\t{at}\t{:?}\t{:?}",
                        verdict.as_ref().map(|p| (&p.placement, &p.assumed_observed_arms)),
                        hazards.hazards.iter().find(|h| h.waived_by.is_empty())
                    );
                }
            }
        })
        .unwrap();
    assert_eq!(shard.outcome.status, slip_model::Status::Ok, "{:?}", shard.outcome);
    assert!(out.is_some());
}

fn main() {
    let args: Vec<_> = env::args().collect();
    let root = Path::new(&args[1]);
    for (label, suffix) in [
        ("w1-identity", "#ifdef A\n#define namespace namespace\n#endif\n"),
        ("w1-control", "#ifdef A\n#define UNUSED namespace\n#endif\n"),
        ("w1-empty", ""),
    ] {
        let main = format!("{W1}{suffix}");
        run(root, label, &[("main.cpp", &main)], "main.cpp", &["-DB"], &["int s()", "\n#ifdef A"]);
    }
    for (name, header, markers) in [
        ("b1", B1, &["inline int s1()", "MAYBE\n", "inline int s3()", "inline int m()"] as &[_]),
        ("k1c", K1C, &["inline int m()", "TWO\n", "inline int n()"]),
        (
            "p24b",
            P24B,
            &["inline int m0()", "inline int s1()", "MAYBE\n", "inline int s3()", "inline int m()"],
        ),
        ("q2d", Q2D, &["inline int s()", "inline int m()", "inline int s2()"]),
    ] {
        for (view, flags) in [("A", &["-DA"] as &[_]), ("base", &[])] {
            run(
                root,
                &format!("{name}-{view}"),
                &[("main.cpp", "#include \"h.h\"\n"), ("h.h", header)],
                "h.h",
                flags,
                markers,
            );
        }
    }
}
