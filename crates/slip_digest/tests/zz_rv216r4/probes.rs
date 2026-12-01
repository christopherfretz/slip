//! Review probes (WP-216 round 4 re-check, rv216r4). Not for merge.

use super::*;

/// (name, extra files, dep.h text, argv with `{root}` replaced, want cause,
/// cmdline groups, predefine groups)
type Probe = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static str,
    &'static [&'static str],
    Option<Cause>,
    u64,
    u64,
);

fn run(probes: &[Probe], main_head: &str) -> Vec<String> {
    let own = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
    let main = format!(
        "{main_head}#include \"own/own.h\"\n#include \"dep/dep.h\"\nint u(acme::T* p) {{ return p->v; }}\n"
    );
    let tail = "namespace dep_ns { void k(); }\n";
    let mut bad = Vec::new();
    for &(name, extra, dep, args, want, groups, predef) in probes {
        let dep = format!("{dep}{tail}");
        let mut files: Vec<(&str, &str)> =
            vec![("own/own.h", own), ("dep/dep.h", dep.as_str()), ("main.cpp", main.as_str())];
        files.extend_from_slice(extra);
        let root = wp180_fr3_case(name, &files);
        let real = std::fs::canonicalize(&root).unwrap();
        let real = real.to_string_lossy().into_owned();
        let args: Vec<Vec<u8>> = args.iter().map(|a| a.replace("{root}", &real).into_bytes()).collect();
        let argr: Vec<&[u8]> = args.iter().map(Vec::as_slice).collect();
        let (out, ok) = wp180_disk_digest(&root, "main.cpp", &argr, |_| {});
        let cause = out.causes.iter().find(|(k, _)| *k == ok).map(|(_, c)| *c);
        let counted: u64 = out.cmdline_skipped_groups.iter().map(|g| g.count).sum();
        let got = (cause, counted, out.predefine_skipped_includes);
        let line = format!("{name}: got {got:?} want {:?}", (want, groups, predef));
        eprintln!("PROBE {line}");
        if got != (want, groups, predef) {
            bad.push(line);
        }
    }
    bad
}

const III: Option<Cause> = Some(Cause::Unsupported("kiln/skipped-include-rows"));
const OWNED: Option<Cause> = Some(Cause::Unsupported("ownership/skipped-group-reads-owned-macro"));

#[test]
fn zz_rv216r4_probes() {
    let probes: &[Probe] = &[
        // Q1 `&&` short-circuit: predefine first (false), `-D` second.
        ("rv-sc-and", &[], "#if __cplusplus < 201103L && !defined(CMD_X)\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_X"], III, 1, 0),
        // `||` short-circuit: predefine first (true would take); make it skipped.
        ("rv-sc-or", &[], "#if __cplusplus < 201103L || !defined(CMD_X)\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_X"], III, 1, 0),
        // Ternary: predefine selects the arm, `-D` in the unselected arm.
        ("rv-ternary", &[], "#if __cplusplus < 201103L ? !defined(CMD_X) : 0\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_X"], III, 1, 0),
        // A `-D` through a forced-include file in the read-only tree.
        ("rv-include-derived", &[("dep/cfg.h", "#ifdef CMD_X\n#define DEP_CFG 1\n#endif\n")],
         "#if !defined(DEP_CFG) && __cplusplus >= 201103L\n#include \"../own/own.h\"\n#endif\n",
         &["-DCMD_X", "-include", "{root}/dep/cfg.h"], III, 1, 0),
        // The same with no predefine: should be a derived command-line group.
        ("rv-include-derived-nopre", &[("dep/cfg.h", "#ifdef CMD_X\n#define DEP_CFG 1\n#endif\n")],
         "#ifndef DEP_CFG\n#include \"../own/own.h\"\n#endif\n",
         &["-DCMD_X", "-include", "{root}/dep/cfg.h"], III, 1, 0),
        // A forced-include file outside both roots (neither owned nor read-only).
        ("rv-include-outside", &[("../rv-cfg-outside.h", "#ifdef CMD_X\n#define DEP_CFG 1\n#endif\n")],
         "#if !defined(DEP_CFG) && __cplusplus >= 201103L\n#include \"../own/own.h\"\n#endif\n",
         &["-DCMD_X", "-include", "{root}/../rv-cfg-outside.h"], III, 1, 0),
        // `__has_include` of a `-D` operand with a predefine.
        ("rv-has-include-d", &[], "#if __has_include(CMD_HDR) && __cplusplus >= 201103L\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_HDR=\"no-such.h\""], III, 1, 0),
        // A `-D` function-like macro applied to a predefine.
        ("rv-fn-d", &[], "#if CHK(__cplusplus)\n#include \"../own/own.h\"\n#endif\n", &["-DCHK(x)=(x<201103L)"], III, 1, 0),
        // Alias of a `-D` defined unconditionally in the read-only file.
        ("rv-alias-d", &[], "#define DEP_A CMD_V\n#if DEP_A && __cplusplus < 201103L\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_V=1"], III, 1, 0),
        // A predefine redefined (undef + define) in the read-only file under a `-D`.
        ("rv-redef-under-d", &[], "#ifdef CMD_X\n#undef __GNUC__\n#define __GNUC__ 3\n#endif\n#if __GNUC__ >= 4\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_X"], III, 1, 0),
        // A predefine `#undef`ed in the read-only file under a `-D`.
        ("rv-undef-under-d", &[], "#ifdef CMD_X\n#undef __STDC_HOSTED__\n#endif\n#if defined(__STDC_HOSTED__) && __cplusplus >= 201103L\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_X"], III, 1, 0),
        // A predefine `#undef`ed in a predefine-governed group (F-1 with #undef).
        ("rv-undef-under-predef", &[], "#if __cplusplus >= 201103L\n#undef __STDC_HOSTED__\n#endif\n#ifdef __STDC_HOSTED__\n#include \"../own/own.h\"\n#endif\n", &[], None, 0, 0),
        // push/pop of a `-D` around an `#undef`, then read with a predefine.
        ("rv-pushpop-d", &[], "#pragma push_macro(\"CMD_X\")\n#undef CMD_X\n#pragma pop_macro(\"CMD_X\")\n#if !defined(CMD_X) && __cplusplus >= 201103L\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_X"], III, 1, 0),
        // push/pop of a predefine: is the restored binding still a predefine?
        ("rv-pushpop-predef", &[], "#pragma push_macro(\"__GNUC__\")\n#undef __GNUC__\n#pragma pop_macro(\"__GNUC__\")\n#if __GNUC__ < 4\n#include \"../own/own.h\"\n#endif\n", &[], None, 0, 1),
        // `-U` then `-D` of a predefine.
        ("rv-u-then-d", &[], "#if __GNUC__ < 4\n#include \"../own/own.h\"\n#endif\n", &["-U__GNUC__", "-D__GNUC__=9"], III, 1, 0),
        // `-D` of a predefine name with the same value.
        ("rv-d-same-value", &[], "#if __STDC_HOSTED__ == 0\n#include \"../own/own.h\"\n#endif\n", &["-D__STDC_HOSTED__=1"], III, 1, 0),
        // `#elif` chain: predefine `#if` (NotTaken), `-D` `#elif` (taken): the `#if` group counted.
        ("rv-elif-predef-then-d", &[], "#if __cplusplus < 201103L\n#include \"../own/own.h\"\n#elif defined(CMD_X)\nint x();\n#endif\n", &["-DCMD_X"], None, 0, 1),
        // `#elif` chain: `-D` `#if` NotTaken, predefine `#elif` NotTaken holding the include.
        ("rv-elif-d-then-predef-inc", &[], "#ifndef CMD_X\nint x();\n#elif __cplusplus < 201103L\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_X"], III, 2, 0),
        // `#elifdef` (C++23) of a `-D` after a predefine opener.
        ("rv-elifndef", &[], "#if __cplusplus < 201103L\nint o();\n#elifndef CMD_X\n#include \"../own/own.h\"\n#endif\n", &["-std=c++23", "-DCMD_X"], III, 1, 0),
        // `defined` produced by a macro expansion.
        ("rv-defined-by-expansion", &[], "#define DEP_CHK defined(CMD_X)\n#if !DEP_CHK && __cplusplus >= 201103L\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_X"], III, 1, 0),
        // A `-D` name formed by token pasting.
        ("rv-paste", &[], "#define DEP_CAT(a, b) a##b\n#if !DEP_CAT(CMD_, X) && __cplusplus >= 201103L\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_X=1"], III, 1, 0),
        // `#elif` of a `-D` not evaluated after a taken predefine branch; `#else` holds the include.
        ("rv-elif-d-noteval", &[], "#if __cplusplus >= 201103L\nint n();\n#elif defined(CMD_X)\nint d();\n#else\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_X"], None, 0, 1),
        // L1 in the read-only file: the `-D` skips a `#define`; the predefine group's `#else` holds the include.
        ("rv-l1-ro", &[], "#ifndef CMD_X\n#define DEP_CFG 1\n#endif\n#if !defined(DEP_CFG) && __cplusplus >= 201103L\nint z();\n#else\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_X"], None, 1, 1),
        // Flag-driven predefines: `-O2` binds `__OPTIMIZE__`.
        ("rv-optimize", &[], "#ifndef __OPTIMIZE__\n#include \"../own/own.h\"\n#endif\n", &["-O2"], None, 0, 1),
        // `-fno-exceptions`: `__cpp_exceptions` unbound -> not a predefine read.
        ("rv-noexcept", &[], "#if __cpp_exceptions\n#include \"../own/own.h\"\n#endif\n", &["-fno-exceptions"], None, 0, 0),
        // The LLVM shape: `-D_GNU_SOURCE` repeats a C++ predefine (a no-op in clang 19).
        ("rv-gnu-d", &[], "#ifndef _GNU_SOURCE\n#include \"../own/own.h\"\n#endif\n", &["-D_GNU_SOURCE"], III, 1, 0),
        ("rv-gnu-pre", &[], "#ifndef _GNU_SOURCE\n#include \"../own/own.h\"\n#endif\n", &[], None, 0, 1),
        // Derived through a read-only definition: pending with the no-op flag, invisible without it.
        ("rv-gnu-derived-d", &[("dep/cfg.h", "#ifdef _GNU_SOURCE\n#define DEP_G 1\n#endif\n")],
         "#include \"cfg.h\"\n#ifndef DEP_G\n#include \"../own/own.h\"\n#endif\n", &["-D_GNU_SOURCE"], III, 1, 0),
        ("rv-gnu-derived-pre", &[("dep/cfg.h", "#ifdef _GNU_SOURCE\n#define DEP_G 1\n#endif\n")],
         "#include \"cfg.h\"\n#ifndef DEP_G\n#include \"../own/own.h\"\n#endif\n", &[], None, 0, 0),
        // Exceptions on: `!__cpp_exceptions` reads a bound predefine.
        ("rv-except", &[], "#if !__cpp_exceptions\n#include \"../own/own.h\"\n#endif\n", &[], None, 0, 1),
    ];
    let bad = run(probes, "");
    // Owned-file redefinition of a predefine before the read-only include.
    let bad2 = run(
        &[
            ("rv-owned-redef", &[], "#if __GNUC__ >= 4\n#include \"../own/own.h\"\n#endif\n", &[], OWNED, 0, 0),
        ],
        "#undef __GNUC__\n#define __GNUC__ 3\n",
    );
    // An owned group derived from `-D` that leaves a name undefined (L1 in an owned file).
    let bad3 = run(
        &[
            ("rv-owned-skipped-def", &[], "#if !defined(OWN_CFG) && __cplusplus >= 201103L\nint z();\n#else\n#include \"../own/own.h\"\n#endif\n", &["-DCMD_X"], None, 0, 1),
        ],
        "#ifndef CMD_X\n#define OWN_CFG 1\n#endif\n",
    );
    let all: Vec<String> = bad.into_iter().chain(bad2).chain(bad3).collect();
    assert!(all.is_empty(), "{all:#?}");
}
