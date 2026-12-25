//! WP-710, KNOWN LIMIT (`spec/verify.md` §2.1 rule (2), "Limits"): wrong
//! images that `slip verify` accepts in both worlds. Each program gives another
//! value in each image, `__builtin_LINE()` behind another `#line`.
//!
//! All but two add, remove or reorder an `#include` line, so that a header is
//! read earlier than before, or another number of times.

use super::built::{gcc, with_linker};
use super::wp710_removed::marked;
use super::{Fixture, declare, image, oracle, proc};

struct Limit {
    name: &'static str,
    /// The values with the image before and the one after.
    values: [i32; 2],
    /// `own/hook.h` with the change, `{-` removed `-}` and `{+` written `+}`.
    hook: &'static str,
    /// What the main file includes after the hook. The last one has `z()`.
    then: &'static [&'static str],
    /// The files besides the group.
    files: &'static [(&'static str, &'static str)],
    /// The header that holds the group, and the condition on it.
    group: (&'static str, &'static str),
}

const ON: &str = "#pragma once\n#define K\n";
const OFF: &str = "#undef K\n";
const GUARDED: &str = "#ifndef ON_H\n#define ON_H\n#define K\n#endif\n";
/// Defines `K` by `N`.
const BY_N: &str = "#undef K\n#ifdef N\n#define K\n#endif\n";
const IFDEF: &str = "#ifdef K";

#[rustfmt::skip]
const LIMITS: &[Limit] = &[
    // The last use of a macro that gives a definition back.
    Limit {
        name: "the use of a macro that pops the definition is removed",
        values: [94, 9],
        hook: "#define K\n#pragma push_macro(\"K\")\n#undef K\n\
               #define POP _Pragma(\"pop_macro(\\\"K\\\")\")\n{-POP-}\n",
        then: &["dep/group.h"],
        files: &[],
        group: ("dep/group.h", IFDEF),
    },
    // The edit wrote the `#`, so the condition has no place in the image
    // before, and no `#else` turns with it. `wp710_removed` has the conditions
    // that keep their `#`.
    Limit {
        name: "a condition is written anew with its #",
        values: [11, 92],
        hook: "#line 7\n{-#if 0-}{+ #if 1+}\n#line 90\n#endif\n\
               inline int l(int v = __builtin_LINE()) { return v; }\n\
               inline int z() { return l(); }\n",
        then: &[],
        files: &[],
        group: ("dep/unread.h", IFDEF),
    },
    // Read-only text defines the name that read-only text asks for.
    Limit {
        name: "a read-only header that undefines is added",
        values: [94, 9],
        hook: "#include \"../dep/on.h\"\n{+#include \"../dep/off.h\"\n+}",
        then: &["dep/group.h"],
        files: &[("dep/on.h", ON), ("dep/off.h", OFF)],
        group: ("dep/group.h", IFDEF),
    },
    Limit {
        name: "a read-only header that defines is removed",
        values: [94, 9],
        hook: "{-#include \"../dep/on.h\"\n-}",
        then: &["dep/group.h"],
        files: &[("dep/on.h", ON)],
        group: ("dep/group.h", IFDEF),
    },
    Limit {
        name: "a read-only header that undefines is removed",
        values: [9, 94],
        hook: "#include \"../dep/on.h\"\n{-#include \"../dep/off.h\"\n-}",
        then: &["dep/group.h"],
        files: &[("dep/on.h", ON), ("dep/off.h", OFF)],
        group: ("dep/group.h", IFDEF),
    },
    Limit {
        name: "a read-only header decides a macro of the next one",
        values: [94, 9],
        hook: "{-#include \"../dep/n.h\"\n-}",
        then: &["dep/by_n.h", "dep/group.h"],
        files: &[("dep/n.h", "#define N\n"), ("dep/by_n.h", BY_N)],
        group: ("dep/group.h", IFDEF),
    },
    // The added line reads a header earlier, and its own line then reads none.
    Limit {
        name: "a read-only header with #pragma once moves before the group",
        values: [9, 94],
        hook: "{+#include \"../dep/on.h\"\n+}",
        then: &["dep/group.h", "dep/on.h"],
        files: &[("dep/on.h", ON)],
        group: ("dep/group.h", IFDEF),
    },
    Limit {
        name: "a read-only header with a guard moves before the group",
        values: [9, 94],
        hook: "{+#include \"../dep/on.h\"\n+}",
        then: &["dep/group.h", "dep/on.h"],
        files: &[("dep/on.h", GUARDED)],
        group: ("dep/group.h", IFDEF),
    },
    Limit {
        name: "a read-only header with #pragma once moves before an #undef",
        values: [94, 9],
        hook: "{+#include \"../dep/on.h\"\n+}",
        then: &["dep/off.h", "dep/on.h", "dep/group.h"],
        files: &[("dep/on.h", ON), ("dep/off.h", OFF)],
        group: ("dep/group.h", IFDEF),
    },
    Limit {
        name: "a read-only header with a guard moves before an #undef",
        values: [94, 9],
        hook: "{+#include \"../dep/on.h\"\n+}",
        then: &["dep/off.h", "dep/on.h", "dep/group.h"],
        files: &[("dep/on.h", GUARDED), ("dep/off.h", OFF)],
        group: ("dep/group.h", IFDEF),
    },
    // The header that moves holds the group.
    Limit {
        name: "a read-only group with #pragma once moves before a read-only #define",
        values: [94, 9],
        hook: "{+#include \"../dep/group.h\"\n+}",
        then: &["dep/on.h", "dep/group.h"],
        files: &[("dep/on.h", ON)],
        group: ("dep/group.h", IFDEF),
    },
    Limit {
        name: "an owned group with #pragma once moves before a read-only #define",
        values: [94, 9],
        hook: "{+#include \"group.h\"\n+}",
        then: &["dep/on.h", "own/group.h"],
        files: &[("dep/on.h", ON)],
        group: ("own/group.h", IFDEF),
    },
    Limit {
        name: "a read-only group with a guard moves before a read-only #define",
        values: [94, 9],
        hook: "{+#include \"../dep/guarded.h\"\n+}",
        then: &["dep/on.h", "dep/guarded.h"],
        files: &[("dep/on.h", ON)],
        group: ("dep/guarded.h", IFDEF),
    },
    Limit {
        name: "an owned group with a guard moves before a read-only #define",
        values: [94, 9],
        hook: "{+#include \"guarded.h\"\n+}",
        then: &["dep/on.h", "own/guarded.h"],
        files: &[("dep/on.h", ON)],
        group: ("own/guarded.h", IFDEF),
    },
    Limit {
        name: "a read-only group moves before an owned #define",
        values: [94, 9],
        hook: "{+#include \"../dep/group.h\"\n+}",
        then: &["own/on.h", "dep/group.h"],
        files: &[("own/on.h", ON)],
        group: ("dep/group.h", IFDEF),
    },
    Limit {
        name: "an owned group moves before an owned #define",
        values: [94, 9],
        hook: "{+#include \"group.h\"\n+}",
        then: &["own/on.h", "own/group.h"],
        files: &[("own/on.h", ON)],
        group: ("own/group.h", IFDEF),
    },
    // An entry is compared with the entry of the same number.
    Limit {
        name: "a header without a guard is read once more",
        values: [94, 9],
        hook: "#define N\n{+#include \"twice.h\"\n+}",
        then: &["dep/by_n.h", "dep/group.h"],
        files: &[
            ("own/twice.h", "#include \"../dep/by_n.h\"\n#undef N\n"),
            ("dep/by_n.h", BY_N),
        ],
        group: ("dep/group.h", IFDEF),
    },
    Limit {
        name: "a header without a guard is read once less",
        values: [9, 94],
        hook: "#define N\n{-#include \"twice.h\"\n-}",
        then: &["dep/by_n.h", "dep/group.h"],
        files: &[
            ("own/twice.h", "#include \"../dep/by_n.h\"\n#undef N\n"),
            ("dep/by_n.h", BY_N),
        ],
        group: ("dep/group.h", IFDEF),
    },
];

/// The programs of [`LIMITS`], each a directory with a unit `<n>.cpp`.
fn programs(f: &Fixture, std: &str) {
    let mut entries = Vec::new();
    for (n, limit) in LIMITS.iter().enumerate() {
        let hook =
            format!("#pragma once\n{}namespace {{-old-}}{{+fresh+}} {{ struct T; }}\n", limit.hook);
        let (before, after, _) = marked(&hook);
        f.write(&format!("s/{n}/own/hook.h"), &before);
        f.write(&format!("post/{n}/own/hook.h"), &after);
        f.both(&format!("{n}/dep/none.h"), "");
        for (path, text) in limit.files {
            f.both(&format!("{n}/{path}"), text);
        }
        let (path, cond) = limit.group;
        let (open, close) = if path.contains("guarded") {
            ("#ifndef GROUP_H\n#define GROUP_H\n", "#endif\n")
        } else {
            ("#pragma once\n", "")
        };
        let group = format!(
            "{open}{cond}\n#line 90\n#else\n#line 7\n#endif\n\
             inline int l(int v = __builtin_LINE()) {{ return v; }}\n\
             inline int z() {{ return l(); }}\n{close}"
        );
        f.both(&format!("{n}/{path}"), &group);
        let include = |path: &&str| format!("#include \"{path}\"\n");
        let includes: String =
            std::iter::once(&"own/hook.h").chain(limit.then).map(include).collect();
        f.both(&format!("{n}/{n}.cpp"), &format!("{includes}int main() {{ return z(); }}\n"));
        entries.push(format!(
            "{{\"directory\": \"{}\", \"file\": \"{n}.cpp\", \
             \"command\": \"clang++ -std={std} -I. -c {n}.cpp\"}}",
            Fixture::text(&f.path(&format!("s/{n}")))
        ));
    }
    f.write("cdb.json", &format!("[{}]", entries.join(",")));
    f.write("t.txt", "relocate old => :: fresh\n");
}

#[test]
fn wp710_an_image_with_another_order_of_includes_is_accepted_known_limit() {
    let gcc = gcc("the programs of WP-710's limits");
    for std in ["c++17", "c++23"] {
        for (tag, world) in [("closed", &[][..]), ("open", &["--open-world"])] {
            let f = Fixture::new(&format!("wp710-limits-{std}-{tag}"));
            programs(&f, std);
            let plan = f.parse_with(world);
            let mut roots = Vec::new();
            let mut args = image(&f, &mut roots);
            let read_only: Vec<String> =
                (0..LIMITS.len()).map(|n| Fixture::text(&f.path(&format!("s/{n}/dep")))).collect();
            let mut declared = args.clone();
            declared.extend(["--owned", "s"]);
            declared.extend(read_only.iter().flat_map(|dir| ["--readonly", dir]));
            let out = declare(&f, &plan, "t.txt", &declared);
            assert_eq!(out.code(), Some(0), "{out:?}");
            args.extend(["--declared", "d.decl"]);
            let (out, _) = f.verify_report(&plan, &args);
            assert_eq!(out.value("verdict"), Some("verified"), "{std} {tag}: {out:?}");
            assert_eq!(out.value("selected"), Some("18 of 18"));
            // The values are those of the images, not of the world.
            if !world.is_empty() {
                continue;
            }
            for (n, limit) in LIMITS.iter().enumerate() {
                for (tree, value) in ["s", "post"].into_iter().zip(limit.values) {
                    let gcc = gcc.as_ref().map(with_linker);
                    for mut compiler in std::iter::once(oracle::oracle().link()).chain(gcc) {
                        compiler.current_dir(f.path(&format!("{tree}/{n}")));
                        compiler.args([&*format!("-std={std}"), "-w", "-I.", &*format!("{n}.cpp")]);
                        let out = compiler.arg("-o").arg(f.path("prog")).output().unwrap();
                        let err = String::from_utf8_lossy(&out.stderr);
                        assert!(out.status.success(), "{}: {err}", limit.name);
                        let code = proc::program(f.path("prog")).status().unwrap().code();
                        assert_eq!(code, Some(value), "{} at {std}: {tree}", limit.name);
                    }
                }
            }
        }
    }
}
