//! Probe: what a flipped group or a computed include of a read-only header
//! brings in, for contents that no declaration of the reader says.
use super::*;

const USES: &str = "#define OWN_NS legacy::size\ninline int w() { return OWN_NS(2); }\n";
const HEAD: &str = "#ifndef OWN_NS\n#define OWN_NS none\n#endif\n\
                    #define DEP_S2(x) #x\n#define DEP_S(x) DEP_S2(x)\n";
/// The library's own unit does not read `dep/dep.h`.
const PLAIN: &str = "int dep_unit() { return 0; }\n";

struct Flip {
    name: &'static str,
    /// `dep/dep.h` after the include.
    tail: &'static str,
    /// What `legacy` and `acme` bring in.
    off: &'static str,
    on: &'static str,
    unit: &'static str,
}

fn flips() -> Vec<Flip> {
    let f = |name, tail, off, on| Flip { name, tail, off, on, unit: PLAIN };
    vec![
        f(
            "macro",
            "namespace dep { inline int z() { return DEP_K; } }\n",
            "#define DEP_K 1\n",
            "#define DEP_K 90\n",
        ),
        f(
            "pack-sizeof",
            "namespace dep { struct S { char c; int i; }; inline int z() { return sizeof(S) == 5 ? 90 : 1; } }\n",
            "",
            "#pragma pack(1)\n",
        ),
        f(
            "pack-offset",
            "namespace dep { struct S { char c; int i; }; inline int z() { S s; return (char*)&s.i - (char*)&s == 1 ? 90 : 1; } }\n",
            "",
            "#pragma pack(1)\n",
        ),
        f(
            "ms-struct",
            "namespace dep { struct B { char a : 4; int b : 4; }; inline int z() { B s[2]; return (char*)&s[1] - (char*)&s[0] == 8 ? 90 : 1; } }\n",
            "",
            "#pragma ms_struct on\n",
        ),
        Flip {
            name: "extname",
            tail: "extern \"C\" int dep_ext(); namespace dep { inline int z() { return dep_ext(); } }\n",
            off: "",
            on: "#pragma redefine_extname dep_ext dep_ext90\n",
            unit: "extern \"C\" int dep_ext() { return 1; }\nextern \"C\" int dep_ext90() { return 90; }\n",
        },
        f(
            "same",
            "namespace dep { inline int z() { return DEP_K; } }\n",
            "#define DEP_K 1\n",
            "#define DEP_K 1\n",
        ),
        f(
            "same-comment",
            "namespace dep { inline int z() { return DEP_K; } }\n",
            "#define DEP_K 1\n",
            "// a\n\n#define DEP_K 1\n",
        ),
        f(
            "file-asm",
            "extern \"C\" int dep_v; namespace dep { inline int z() { return dep_v; } }\n",
            "asm(\".data\\n.globl dep_v\\ndep_v: .long 1\\n.text\\n\");\n",
            "asm(\".data\\n.globl dep_v\\ndep_v: .long 90\\n.text\\n\");\n",
        ),
        f(
            "static-init",
            "namespace dep { inline int z() { return g(); } }\n",
            "namespace dep { inline int& g() { static int v = 1; return v; } }\n",
            "namespace dep { inline int& g() { static int v = 1; return v; } static int set = (g() = 90); }\n",
        ),
        f(
            "init-order",
            "namespace dep { inline int z() { return g; } }\n",
            "namespace dep { extern int g; int g = 0; }\n#include \"dep/s90.h\"\n#include \"dep/s1.h\"\n",
            "namespace dep { extern int g; int g = 0; }\n#include \"dep/s1.h\"\n#include \"dep/s90.h\"\n",
        ),
        f(
            "ctor-attr",
            "namespace dep { inline int z() { return g; } }\n",
            "namespace dep { static int g = 1; }\n",
            "namespace dep { static int g = 1; __attribute__((constructor)) static void c() { g = 90; } }\n",
        ),
        f(
            "specialised",
            "namespace dep { inline int z() { return T<int>::v(); } }\n",
            "namespace dep { template <class> struct T { static int v() { return 1; } }; }\n",
            "namespace dep { template <class> struct T { static int v() { return 1; } }; template <> struct T<int> { static int v() { return 90; } }; }\n",
        ),
        f(
            "using-directive",
            "namespace dep { inline int z() { return pick(1); } }\n",
            "namespace alt { inline int pick(int) { return 90; } } namespace dep { inline int pick(long) { return 1; } }\n",
            "namespace alt { inline int pick(int) { return 90; } } namespace dep { inline int pick(long) { return 1; } using alt::pick; }\n",
        ),
        f(
            "line",
            "namespace dep { inline int z() { return __LINE__ > 80 ? 90 : 1; } }\n",
            "",
            "#define DEP_L\n",
        ),
        f(
            "line-directive",
            "namespace dep { inline int z() { return __LINE__ > 80 ? 90 : 1; } }\n",
            "",
            "#line 90\n",
        ),
        f(
            "builtin-line",
            "#if defined DEP_L\n#line 90\n#else\n#line 7\n#endif\nnamespace dep { inline int l(int v = __builtin_LINE()) { return v; } inline int z() { return l() > 80 ? 90 : 1; } }\n",
            "",
            "#define DEP_L\n",
        ),
        f(
            "file-macro",
            "namespace dep { inline int z() { return named(); } }\n",
            "namespace dep { inline int named() { return __FILE__[sizeof(__FILE__) - 4] == 'e' ? 90 : 1; } }\n",
            "namespace dep { inline int named() { return __FILE__[sizeof(__FILE__) - 4] == 'e' ? 90 : 1; } }\n",
        ),
        f(
            "file-builtin",
            "namespace dep { inline int z() { return named(); } }\n",
            "namespace dep { inline int named(const char* f = __builtin_FILE()) { return __builtin_strlen(__builtin_strrchr(f, 47)); } inline int y() { return named(); } }\n#undef DEP_Y\n#define DEP_Y 1\n",
            "namespace dep { inline int named(const char* f = __builtin_FILE()) { return __builtin_strlen(__builtin_strrchr(f, 47)); } inline int y() { return named(); } }\n#undef DEP_Y\n#define DEP_Y 1\n",
        ),
        f(
            "fenv-round",
            "namespace dep { inline double q() { return 1.0 / 3.0; } inline int z() { volatile double d = 0x1.5555555555555p-2; return q() > d ? 90 : 1; } }\n",
            "",
            "#pragma STDC FENV_ROUND FE_UPWARD\n",
        ),
        f(
            "fp-eval",
            "namespace dep { inline bool nan(double d) { return d != d; } inline int z() { volatile double d = __builtin_nan(\"\"); return nan(d) ? 1 : 90; } }\n",
            "",
            "#pragma float_control(precise, off)\n#pragma clang fp reassociate(on)\n",
        ),
        f(
            "gcc-optimize",
            "namespace dep { inline int z() { volatile double d = __builtin_nan(\"\"); return __builtin_isnan(d) ? 1 : 90; } }\n",
            "",
            "#pragma GCC optimize(\"finite-math-only\")\n",
        ),
        f(
            "push-macro",
            "#pragma pop_macro(\"DEP_K\")\nnamespace dep { inline int z() { return DEP_K; } }\n",
            "#define DEP_K 1\n#pragma push_macro(\"DEP_K\")\n",
            "#define DEP_K 90\n#pragma push_macro(\"DEP_K\")\n#undef DEP_K\n#define DEP_K 1\n",
        ),
        f(
            "counter",
            "namespace dep { inline int z() { return __COUNTER__ ? 90 : 1; } }\n",
            "",
            "namespace dep { enum { c = __COUNTER__ }; }\n",
        ),
        f(
            "default-arg",
            "namespace dep { inline int z() { return d(); } }\n",
            "namespace dep { inline int d(int v = 1) { return v; } }\n",
            "namespace dep { inline int d(int v = 90) { return v; } }\n",
        ),
        f(
            "exists-only",
            "namespace dep { template <class T> int has(T) { return requires { typename T::on; } ? 90 : 1; } inline int z() { return has(X{}); } }\n",
            "namespace dep { struct X { }; }\n",
            "namespace dep { struct X { using on = int; }; }\n",
        ),
    ]
}

fn program(flip: &Flip, group: bool, before_own: bool) -> Program<'static> {
    let main = if before_own {
        format!(
            "#include \"own/own.h\"\n{USES}#include \"dep/dep.h\"\nint main() {{ return OWN_NS(1) + dep::z(); }}\n"
        )
    } else {
        format!(
            "#include \"own/own.h\"\n{USES}#include \"dep/dep.h\"\nint main() {{ return legacy::size(1) + dep::z(); }}\n"
        )
    };
    let include = if group {
        "#if __has_include(DEP_S(dep/x/OWN_NS.h))\n#include \"dep/on.h\"\n#else\n#include \"dep/off.h\"\n#endif\n"
    } else {
        "#include DEP_S(dep/OWN_NS.h)\n"
    };
    let mut p = library("")
        .with("code/m.cpp", &main)
        .with("dep/dep.h", &format!("#pragma once\n{HEAD}{include}{}", flip.tail))
        .with("dep/dep.cpp", flip.unit)
        .with("dep/s1.h", "namespace dep { static int s1 = (g = 1); }\n")
        .with("dep/s90.h", "namespace dep { static int s90 = (g = 90); }\n");
    p = if group {
        p.with("dep/x/acme::size.h", "").with("dep/on.h", flip.on).with("dep/off.h", flip.off)
    } else {
        p.with("dep/legacy::size.h", flip.off).with("dep/acme::size.h", flip.on)
    };
    p.library = Some(&[]);
    p
}

#[test]
fn zz_flips() {
    let only = std::env::var("ZZ_ONLY").unwrap_or_default();
    let open = std::env::var("ZZ_OPEN").is_ok();
    let std = std::env::var("ZZ_STD").unwrap_or("c++20".into());
    let mut wrong = Vec::new();
    for flip in flips().iter().filter(|f| only.is_empty() || f.name == only) {
        for (shape, group, own) in [
            ("computed", false, false),
            ("has-include", true, false),
            ("computed-all", false, true),
        ] {
            let p = program(flip, group, own);
            for mode in MODES {
                let options = if open { OPEN } else { &[] };
                let what = format!("{} {shape} {}", flip.name, mode.first().unwrap_or(&"ordinary"));
                let run = || {
                    p.migrate(&format!("zz-{}-{shape}", flip.name), &std, &[mode, options].concat())
                };
                let Ok(did) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) else {
                    println!("zz BROKEN {what}");
                    continue;
                };
                let macro_moved = did.patch.contains("+#define OWN_NS");
                let bad = did.after.as_ref().is_some_and(|a| *a != did.before);
                println!(
                    "zz {} {what}: {:?} -> {:?} macro_moved={macro_moved} stop={:?}",
                    if bad { "WRONG" } else { "ok" },
                    did.before,
                    did.after,
                    get_str(&did.summary, "stop_reason")
                );
                if std::env::var("ZZ_TEXT").is_ok() {
                    println!("{}\n{}\n{:#?}", did.text, did.patch, did.summary.get("refutations"));
                    println!("{}", json::write_compact(&did.summary).unwrap());
                }
                if bad {
                    wrong.push(what);
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Which uses of the macro in a directive leave its definition editable.
#[test]
fn zz_editable() {
    let include = "#include \"dep/k9.h\"\n#endif\n";
    let z = "#ifndef DEP_K\n#define DEP_K 1\n#endif\nnamespace dep { inline int z() { return DEP_K; } }\n";
    let second = "#define DEP_P2(a, b, ...) b\n#define DEP_P(...) DEP_P2(__VA_ARGS__)\n";
    let text = "#define DEP_S2(x) #x\n#define DEP_S(x) DEP_S2(x)\n";
    for (name, body, group) in [
        ("none", "legacy::size", String::new()),
        ("none-call", "legacy::size(2)", String::new()),
        ("defined", "legacy::size(2)", format!("#ifndef OWN_CALL\n{include}")),
        (
            "if-second",
            "legacy::size",
            format!(
                "{second}#define acme ~, 1,\n#if DEP_P(OWN_CALL, 0, 0)\n#undef acme\n{include}#undef acme\n"
            ),
        ),
        (
            "if-second-call",
            "legacy::size(2)",
            format!(
                "{second}#define acme ~, 1,\n#if DEP_P(OWN_CALL, 0, 0)\n#undef acme\n{include}#undef acme\n"
            ),
        ),
        (
            "text-only",
            "legacy::size(2)",
            format!("{text}inline const char* dep_s() {{ return DEP_S(OWN_CALL); }}\n"),
        ),
        (
            "if-zero",
            "legacy::size(2)",
            format!("{second}#define DEP_ZERO(x) 0\n#if DEP_ZERO(OWN_CALL)\n{include}"),
        ),
        (
            "has-include",
            "legacy::size(2)",
            format!("{text}#if __has_include(DEP_S(dep/OWN_CALL.h))\n{include}"),
        ),
    ] {
        let call = if body.ends_with(')') { "OWN_CALL" } else { "OWN_CALL(2)" };
        let main = format!(
            "#include \"own/own.h\"\n#include \"own/hook.h\"\ninline int w() {{ return {call}; }}\n#include \"dep/dep.h\"\n\
             int main() {{ return legacy::size(1) + dep::z(); }}\n"
        );
        for alias in [false] {
            let mut p = library("")
                .with("code/m.cpp", &main)
                .with("code/own/hook.h", &format!("#pragma once\n#define OWN_CALL {body}\n"))
                .with("dep/dep.h", &format!("#pragma once\n{group}{z}"))
                .with("dep/k9.h", "#undef DEP_K\n#define DEP_K 90\n")
                .with("dep/acme::size(2).h", "")
                .with("dep/dep.cpp", PLAIN);
            p.library = Some(&[]);
            for mode in MODES {
                let more: &[&str] = if alias { &["--no-old-spelling-aliases"] } else { &[] };
                let did = p.migrate(&format!("zze-{name}"), "c++20", &[mode, more].concat());
                println!(
                    "zz {name} noalias={alias} {}: {:?} -> {:?} moved={} stop={:?}",
                    mode.first().unwrap_or(&"ordinary"),
                    did.before,
                    did.after,
                    did.patch.contains("+#define OWN_CALL"),
                    get_str(&did.summary, "stop_reason")
                );
            }
        }
    }
}

/// The macro's use in C++ is in one unit, the directive that expands it in
/// another, whose two images then differ by what the include brings in.
fn split(flip: &Flip, group: bool, own: bool) -> Program<'static> {
    let include = if group {
        "#if __has_include(DEP_S(dep/x/OWN_NS.h))\n#include \"dep/on.h\"\n#else\n#include \"dep/off.h\"\n#endif\n"
    } else {
        "#include DEP_S(dep/OWN_NS.h)\n"
    };
    let own_h = if own { "#include \"own/own.h\"\n" } else { "" };
    let mut p = library("")
        .with("code/m.cpp", "#include \"own/own.h\"\n#include \"own/hook.h\"\nint b();\ninline int w() { return OWN_NS(2); }\nint main() { return legacy::size(1) + b(); }\n")
        .with("code/own/hook.h", "#pragma once\n#define OWN_NS legacy::size\n")
        .with("code/b.cpp", &format!("{own_h}#include \"own/hook.h\"\n#include \"dep/dep.h\"\nint b() {{ return dep::z(); }}\n"))
        .with("dep/dep.h", &format!("#pragma once\n{HEAD}{include}{}", flip.tail))
        .with("dep/dep.cpp", flip.unit)
        .with("dep/s1.h", "namespace dep { static int s1 = (g = 1); }\n")
        .with("dep/s90.h", "namespace dep { static int s90 = (g = 90); }\n");
    p = if group {
        p.with("dep/x/::acme::size.h", "").with("dep/on.h", flip.on).with("dep/off.h", flip.off)
    } else {
        p.with("dep/legacy::size.h", flip.off).with("dep/::acme::size.h", flip.on)
    };
    p.library = Some(&[]);
    p.more = &["code/b.cpp"];
    p
}

#[test]
fn zz_split() {
    let only = std::env::var("ZZ_ONLY").unwrap_or_default();
    let open = std::env::var("ZZ_OPEN").is_ok();
    let std = std::env::var("ZZ_STD").unwrap_or("c++20".into());
    let mut wrong = Vec::new();
    for flip in flips().iter().filter(|f| only.is_empty() || f.name == only) {
        for (shape, group, own) in [
            ("computed", false, false),
            ("has-include", true, false),
            ("computed-own", false, true),
        ] {
            let p = split(flip, group, own);
            for mode in MODES {
                let options = if open { OPEN } else { &[] };
                let what = format!("{} {shape} {}", flip.name, mode.first().unwrap_or(&"ordinary"));
                let run = || {
                    p.migrate(&format!("zs-{}-{shape}", flip.name), &std, &[mode, options].concat())
                };
                let Ok(did) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) else {
                    println!("zz BROKEN {what}");
                    continue;
                };
                let moved = did.patch.contains("+#define OWN_NS");
                let bad = did.after.as_ref().is_some_and(|a| *a != did.before);
                println!(
                    "zz {} {what}: {:?} -> {:?} moved={moved} stop={:?}",
                    if bad { "WRONG" } else { "ok" },
                    did.before,
                    did.after,
                    get_str(&did.summary, "stop_reason")
                );
                if std::env::var("ZZ_TEXT").is_ok() {
                    println!("{}\n{}", did.text, did.patch);
                }
                if bad {
                    wrong.push(what);
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A group that the run's own edit makes a reader take is listed, as one that
/// stays skipped is. No `#else`: after the edit the reader skips nothing.
#[test]
fn zz_flipped_group_is_listed() {
    let all = flips();
    let line = all.iter().find(|f| f.name == "line").unwrap();
    for stays in [true, false] {
        let mut p = split(line, true, false);
        for (file, text) in &mut p.files {
            if *file == "dep/dep.h" {
                *text = text.replace("#else\n#include \"dep/off.h\"\n", "");
            }
        }
        if stays {
            p.files.retain(|(file, _)| !file.starts_with("dep/x/"));
            p = p.with("dep/x/other.h", "");
        }
        for mode in MODES {
            let did = p.migrate("zl", "c++20", mode);
            assert!(did.patch.contains("+#define OWN_NS"), "{stays} {mode:?}: {}", did.text);
            println!(
                "zz listed stays={stays} {mode:?}: {}",
                did.text.contains("rest on the declaration")
            );
            assert!(did.text.contains("rest on the declaration"), "{stays} {mode:?}: {}", did.text);
        }
    }
}
