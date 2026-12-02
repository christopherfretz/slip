//! Review probes (WP-216 round 5 re-check, review-216r5). Not for merge.
//! Bug class: a configuration input whose provenance is lost on the way to
//! the group's decision. Shapes: `-U` of a predefine, `-include` of a file
//! that `#define`s a predefine's name identically, `defined(predefine)` with
//! a `-D` in the same condition. clang 19 proofs: `.build/review-216-r5/clang`.

use super::*;

/// (name, extra files, dep.h text, argv with `{root}` replaced)
type Probe = (&'static str, &'static [(&'static str, &'static str)], &'static str, &'static [&'static str]);

fn run(probes: &[Probe]) -> Vec<String> {
    let own = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
    let main = "#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) { return p->v; }\n";
    let tail = "namespace dep_ns { void k(); }\n";
    let mut lines = Vec::new();
    for &(name, extra, dep, args) in probes {
        let dep = format!("{dep}{tail}");
        let mut files: Vec<(&str, &str)> =
            vec![("own/own.h", own), ("dep/dep.h", dep.as_str()), ("main.cpp", main)];
        files.extend_from_slice(extra);
        let root = wp180_fr3_case(name, &files);
        let real = std::fs::canonicalize(&root).unwrap();
        let real = real.to_string_lossy().into_owned();
        let args: Vec<Vec<u8>> =
            args.iter().map(|a| a.replace("{root}", &real).into_bytes()).collect();
        let argr: Vec<&[u8]> = args.iter().map(Vec::as_slice).collect();
        let (out, ok) = wp180_disk_digest(&root, "main.cpp", &argr, |_| {});
        let cause = out.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);
        let counted: u64 = out.cmdline_skipped_groups.iter().map(|g| g.count).sum();
        let line = format!("{name}: {:?}", (cause, counted, out.predefine_skipped_includes));
        eprintln!("PROBE {line}");
        lines.push(line);
    }
    lines
}

#[test]
fn zz_review_216r5_probes() {
    const PRE_GNU: &[(&str, &str)] = &[
        ("dep/pre.h", "#define _GNU_SOURCE 1\n"),
        ("own/pre.h", "#define _GNU_SOURCE 1\n"),
        ("../r5-pre-out.h", "#define _GNU_SOURCE 1\n"),
    ];
    const PRE_UNDEF: &[(&str, &str)] = &[("dep/pre.h", "#undef _GNU_SOURCE\n")];
    const CFG_U: &[(&str, &str)] =
        &[("dep/cfg.h", "#ifndef _GNU_SOURCE\n#define DEP_G 1\n#endif\n")];
    let probes: &[Probe] = &[
        // V1: -U of a predefine.
        ("r5-u1", &[], "#ifdef _GNU_SOURCE\n#include \"../own/own.h\"\n#endif\n", &["-U_GNU_SOURCE"]),
        ("r5-u1-base", &[], "#ifdef _GNU_SOURCE\nint z();\n#else\n#include \"../own/own.h\"\n#endif\n", &[]),
        ("r5-u2", &[], "#ifndef __GNUC__\nint z();\n#else\n#include \"../own/own.h\"\n#endif\n", &["-U__GNUC__"]),
        ("r5-u3", &[], "#if defined(__OPTIMIZE__)\n#include \"../own/own.h\"\n#endif\n", &["-O2", "-U__OPTIMIZE__"]),
        ("r5-u4-unbound", &[], "#if defined(__OPTIMIZE__)\n#include \"../own/own.h\"\n#endif\n", &["-O0", "-U__OPTIMIZE__"]),
        ("r5-u5-derived", CFG_U, "#include \"cfg.h\"\n#ifdef DEP_G\nint z();\n#else\n#include \"../own/own.h\"\n#endif\n", &["-U_GNU_SOURCE"]),
        ("r5-u5-derived-base", CFG_U, "#include \"cfg.h\"\n#ifndef DEP_G\nint z();\n#else\n#include \"../own/own.h\"\n#endif\n", &[]),
        ("r5-u6-hosted", &[], "#if __STDC_HOSTED__\n#include \"../own/own.h\"\n#endif\n", &["-U__STDC_HOSTED__"]),
        // V2: -include of a file defining a predefine identically.
        ("r5-i1-ro", PRE_GNU, "#ifndef _GNU_SOURCE\n#include \"../own/own.h\"\n#endif\n", &["-include", "{root}/dep/pre.h"]),
        ("r5-i1-base", PRE_GNU, "#ifndef _GNU_SOURCE\n#include \"../own/own.h\"\n#endif\n", &[]),
        ("r5-i1-own", PRE_GNU, "#ifndef _GNU_SOURCE\n#include \"../own/own.h\"\n#endif\n", &["-include", "{root}/own/pre.h"]),
        ("r5-i1-out", PRE_GNU, "#ifndef _GNU_SOURCE\n#include \"../own/own.h\"\n#endif\n", &["-include", "{root}/../r5-pre-out.h"]),
        ("r5-i1-u-ro", PRE_GNU, "#ifndef _GNU_SOURCE\n#include \"../own/own.h\"\n#endif\n", &["-U_GNU_SOURCE", "-include", "{root}/dep/pre.h"]),
        ("r5-i2-undef-ro", PRE_UNDEF, "#ifdef _GNU_SOURCE\n#include \"../own/own.h\"\n#endif\n", &["-include", "{root}/dep/pre.h"]),
        ("r5-i3-hosted-ro", &[("dep/pre.h", "#define __STDC_HOSTED__ 1\n")], "#if __STDC_HOSTED__ == 0\n#include \"../own/own.h\"\n#endif\n", &["-include", "{root}/dep/pre.h"]),
        // V3: defined(predefine) with a -D in the same condition.
        ("r5-d1", &[], "#if defined(__GNUC__) && !defined(CMD_X)\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_X"]),
        ("r5-d2-sc", &[], "#if !defined(__GNUC__) && defined(CMD_X)\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_X"]),
        ("r5-d2-sc-nod", &[], "#if !defined(__GNUC__) && defined(CMD_X)\n#include \"../own/own.h\"\n#endif\n", &[]),
        ("r5-d3-or", &[], "#if defined(CMD_X) || !defined(__GNUC__)\nint z();\n#else\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_X"]),
        ("r5-d4", &[], "#if defined(CMD_X) && !defined(__GNUC__)\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_X"]),
        ("r5-d5-value", &[], "#if defined(__GNUC__) && CMD_V\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_V=0"]),
        ("r5-d6-in-d", &[], "#if !CHK\n#include \"../own/own.h\"\n#endif\n", &["-DCHK=defined(__GNUC__)"]),
        ("r5-d7-elif", &[], "#if defined(CMD_X)\nint z();\n#elif !defined(__GNUC__)\nint y();\n#else\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_X"]),
        // -m*: a target feature macro bound by a flag (spec §2.1 (iii) names `-m*`).
        ("r5-m-avx2", &[], "#ifndef __AVX2__\n#include \"../own/own.h\"\n#endif\n", &["--target=x86_64-unknown-linux-gnu", "-mavx2"]),
        ("r5-m-sse2", &[], "#ifndef __SSE2__\n#include \"../own/own.h\"\n#endif\n", &["--target=x86_64-unknown-linux-gnu"]),
        ("r5-m-noavx2", &[], "#ifdef __AVX2__\n#include \"../own/own.h\"\n#endif\n", &["--target=x86_64-unknown-linux-gnu"]),
    ];
    let lines = run(probes);
    eprintln!("PROBES-END\n{}", lines.join("\n"));
}
