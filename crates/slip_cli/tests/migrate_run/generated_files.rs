//! WP-1021. Files that the project's own build writes (`gen/` here), on the one
//! pass. Such a file is an ordinary file. By default it is read-only: what it
//! declares stays, what it includes is read-only for that reader, and the rest
//! moves. With its directory in `--owned` it moves with the rest. An image that
//! treated it as neither is wrong or does not compile, so each program is built
//! and run from the sources and from the published image, and the whole text of
//! what is published is compared. Nothing is published where a generated file
//! names what would have to move.
use super::*;

const KIT: [&str; 4] = ["--judged-control", "--outcome-digest", "only", "--unlisted-readonly"];

/// A program: its files (`-> x` is a symbolic link to `x`), its units with their
/// flags, and the options beside `--owned src`. An `@` is the root of the tree.
struct Case<'a> {
    files: &'a [(&'a str, &'a str)],
    units: &'a [(&'a str, &'a [&'a str])],
    options: &'a [&'a str],
}

/// One unit without a flag of its own.
const MAIN: &[(&str, &[&str])] = &[("src/m.cpp", &[])];
const OWNED: &[&str] = &["--owned", "@/gen"];

struct Ran {
    tag: String,
    code: i32,
    out: String,
    summary: Value,
    patch: Option<String>,
    /// The program's exit code from the sources, and from the published image.
    values: [Option<i32>; 2],
}

impl Case<'_> {
    fn run(&self, tag: &str) -> Ran {
        let scratch = test_root(&format!("generated-{tag}"));
        let root = scratch.to_path_buf();
        let at = root.to_str().unwrap().to_owned();
        for (file, text) in self.files {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            if let Some(target) = text.strip_prefix("-> ") {
                std::os::unix::fs::symlink(root.join(target), path).unwrap();
            } else {
                fs::write(path, text.replace('@', &at)).unwrap();
            }
        }
        let words_of = |(file, flags): &(&str, &[&str])| -> Vec<String> {
            let flags = flags.iter().map(|f| f.replace('@', &at));
            ["-std=c++20".to_owned(), format!("-I{at}/src"), format!("-I{at}/gen")]
                .into_iter()
                .chain(flags)
                .chain([format!("{at}/{file}")])
                .collect()
        };
        let compiler = oracle::oracle().as_command_word().to_str().unwrap().to_owned();
        let entries = self.units.iter().map(|unit| {
            let words = [vec![compiler.clone(), "-c".to_owned()], words_of(unit)].concat();
            let words: Vec<_> = words.iter().map(|w| format!("\"{w}\"")).collect();
            format!(
                "{{\"directory\": \"{at}\", \"file\": \"{at}/{}\", \"arguments\": [{}]}}",
                unit.0,
                words.join(", ")
            )
        });
        let db = root.join("compile_commands.json");
        fs::write(&db, format!("[{}]", entries.collect::<Vec<_>>().join(",\n"))).unwrap();
        let mut args = os(&["migrate", "run", "--from", "old", "--to", "neu", "-j", "1"]);
        args.extend(os(&KIT));
        args.extend(["--owned".into(), root.join("src").into()]);
        args.extend(self.options.iter().map(|o| OsString::from(o.replace('@', &at))));
        let [patch, vfs, summary] =
            ["final.patch", "vfs.json", "summary.json"].map(|file| root.join(file));
        for (flag, path) in [
            ("--db", &db),
            ("--store", &root.join("store")),
            ("--summary", &summary),
            ("--relative-to", &root),
            ("--vfs", &vfs),
            ("--patch", &patch),
        ] {
            args.extend([flag.into(), path.into()]);
        }
        let (code, out, err) = run_slip_env(&args, Some("1"));
        let summary = fs::read(&summary).unwrap_or_else(|_| panic!("{tag}: {out}\n{err}"));
        let summary = json::parse(&summary).unwrap();
        let patch = fs::read_to_string(patch).ok();
        let value = |vfs: Option<&Path>| {
            let mut objects = vec![];
            for (i, unit) in self.units.iter().enumerate() {
                let object = root.join(format!("{i}.o"));
                let mut clang = oracle::oracle().compile();
                if let Some(vfs) = vfs {
                    clang.arg("-ivfsoverlay").arg(vfs);
                }
                let out =
                    clang.args(words_of(unit)).arg("-c").arg("-o").arg(&object).output().unwrap();
                let said = String::from_utf8_lossy(&out.stderr);
                assert!(out.status.success(), "{tag}: {}: {said}\n{patch:?}", unit.0);
                objects.push(object);
            }
            let program = root.join("program");
            let out = oracle::oracle().link().args(objects).arg("-o").arg(&program).output();
            let out = out.unwrap();
            let said = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{tag}: {said}\n{patch:?}");
            proc::program(program).status().unwrap().code()
        };
        let published = patch.as_ref().is_some_and(|p| !p.is_empty());
        let values = [value(None), if published { value(Some(&vfs)) } else { None }];
        assert_eq!(vfs.exists(), patch.is_some(), "{tag}: {out}");
        Ran { tag: tag.into(), code, out, summary, patch, values }
    }
}

impl Ran {
    /// The image is published, the program has the same value `value` in it, and
    /// `text` is every file it changes with every line it writes there.
    fn published(&self, value: i32, text: &str) {
        assert_eq!((self.code, self.stop()), (0, "refusal_free"), "{self}");
        assert_eq!(self.values, [Some(value); 2], "{self}");
        let patch = self.patch.as_deref().unwrap();
        let added: Vec<_> = patch
            .lines()
            .filter_map(|l| {
                l.strip_prefix("+++ ")
                    .map(|f| format!("{f}:"))
                    .or_else(|| l.strip_prefix('+').map(str::to_owned))
            })
            .filter(|l| !l.is_empty())
            .collect();
        assert_eq!(added.join("\n"), text.trim_end(), "{self}");
    }

    /// Nothing has to move, and the image is the sources.
    fn unchanged(&self) {
        assert_eq!((self.code, self.stop()), (0, "base_verified"), "{self}");
        assert_eq!(self.patch.as_deref(), Some(""), "{self}");
    }

    /// The image is refused and nothing is written.
    fn conflicts(&self) {
        assert_eq!((self.code, self.stop()), (1, "conflicts"), "{self}");
        assert_eq!(get_str(&self.summary, "plan_state"), Some("conflicts"), "{self}");
        assert_eq!(self.patch, None, "{self}");
    }

    fn stop(&self) -> &str {
        get_str(&self.summary, "stop_reason").unwrap()
    }
}

impl std::fmt::Display for Ran {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let patch = self.patch.as_deref().unwrap_or("no patch");
        write!(f, "{} exit {} {:?}\n{}\n{patch}", self.tag, self.code, self.values, self.out)
    }
}

const LIB: &str = "#pragma once\nnamespace old { inline int f() { return 3; } }\n";
const LIB_MOVED: &str = "src/lib.h:\nnamespace neu { inline int f() { return 3; } }\n";
const GEN: &str = "#pragma once\nnamespace old { struct G { int v = 4; }; }\n";
const USES_BOTH: &str = "#include \"lib.h\"\n#include \"gen.h\"\n\
    int main() { old::G g; return g.v + old::f(); }\n";

/// The class of the generated header keeps its name, in the header and where
/// `m.cpp` names it. An image that moves the name in `m.cpp` alone does not compile.
#[test]
fn a_class_of_a_generated_header_stays_beside_a_mover() {
    let stays =
        format!("{LIB_MOVED}src/m.cpp:\nint main() {{ old::G g; return g.v + neu::f(); }}\n");
    let files = [("src/lib.h", LIB), ("src/m.cpp", USES_BOTH), ("gen/gen.h", GEN)];
    Case { files: &files, units: MAIN, options: &[] }.run("header").published(7, &stays);
    // The generated header lies in the owned tree and is read-only by choice.
    let files = [("src/lib.h", LIB), ("src/m.cpp", USES_BOTH), ("src/out/gen.h", GEN)];
    let units: &[(&str, &[&str])] = &[("src/m.cpp", &["-I@/src/out"])];
    let inside = Case { files: &files, units, options: &["--readonly", "@/src/out"] };
    inside.run("header-inside").published(7, &stays);
    // `gen/` is owned, but its header is a link to a file that is not.
    let files = [
        ("src/lib.h", LIB),
        ("src/m.cpp", USES_BOTH),
        ("dep/gen.h", GEN),
        ("gen/gen.h", "-> dep/gen.h"),
    ];
    Case { files: &files, units: MAIN, options: OWNED }.run("header-link").published(7, &stays);
}

/// The same program with `gen/` owned: the generated header is edited too.
#[test]
fn a_class_of_an_owned_generated_header_moves() {
    let files = [("src/lib.h", LIB), ("src/m.cpp", USES_BOTH), ("gen/gen.h", GEN)];
    Case { files: &files, units: MAIN, options: OWNED }.run("header-owned").published(
        7,
        &format!(
            "gen/gen.h:\nnamespace neu {{ struct G {{ int v = 4; }}; }}\n{LIB_MOVED}\
             src/m.cpp:\nint main() {{ neu::G g; return g.v + neu::f(); }}\n"
        ),
    );
}

/// An owned block holds an `#include` of a generated fragment. The class of the
/// fragment is of a read-only file, so the block is split round the directive.
/// An image that moves the whole block compiles, and moves a class of a file that
/// other code can include. With `gen/` owned the whole block moves.
#[test]
fn a_generated_fragment_in_an_owned_block_keeps_its_namespace() {
    let files = [
        (
            "src/x.h",
            "#pragma once\nnamespace old {\n#include \"XGen.inc\"\n\
             inline int f() { return 3; }\n}\n",
        ),
        (
            "src/m.cpp",
            "#include \"x.h\"\n#include \"gen.h\"\n\
          int main() { old::X x; old::G g; return x.v + g.v + old::f(); }\n",
        ),
        ("gen/XGen.inc", "struct X { int v = 1; };\n"),
        ("gen/gen.h", GEN),
    ];
    Case { files: &files, units: MAIN, options: &[] }.run("fragment").published(
        8,
        "src/m.cpp:\nint main() { old::X x; old::G g; return x.v + g.v + neu::f(); }\n\
         src/x.h:\nnamespace neu {\n} namespace old {\n#line 3\n} namespace neu {\n#line 4\n",
    );
    Case { files: &files, units: MAIN, options: OWNED }.run("fragment-owned").published(
        8,
        "gen/gen.h:\nnamespace neu { struct G { int v = 4; }; }\n\
         src/m.cpp:\nint main() { neu::X x; neu::G g; return x.v + g.v + neu::f(); }\n\
         src/x.h:\nnamespace neu {\n",
    );
}

/// The build writes the main file of a unity build. The code it includes is
/// read-only for that reader, so nothing moves, also not for a second reader of
/// the same header. With `gen/` owned everything moves.
#[test]
fn a_generated_unity_file_holds_what_it_includes() {
    let files = [
        ("src/lib.h", LIB),
        (
            "src/a.cpp",
            "#include \"lib.h\"\nint other();\nnamespace old { int use() { return f(); } }\n\
             int main() { return old::use() + other(); }\n",
        ),
        ("src/b.cpp", "#include \"lib.h\"\nint other() { return old::f(); }\n"),
        ("gen/unity.cpp", "#include \"@/src/a.cpp\"\n"),
    ];
    let units: &[(&str, &[&str])] = &[("gen/unity.cpp", &[]), ("src/b.cpp", &[])];
    let read_only = Case { files: &files, units, options: &[] }.run("unity");
    read_only.unchanged();
    assert_eq!(get_str(&read_only.summary, "plan_state"), Some("partial"), "{read_only}");
    Case { files: &files, units, options: OWNED }.run("unity-owned").published(
        6,
        &format!(
            "src/a.cpp:\nnamespace neu {{ int use() {{ return f(); }} }}\n\
             int main() {{ return neu::use() + other(); }}\n\
             src/b.cpp:\nint other() {{ return neu::f(); }}\n{LIB_MOVED}"
        ),
    );
}

/// A source of a dependency reads the generated header, or an installed copy of
/// it. `gen/` is owned, but the class is an entity of the dependency too and
/// stays. An image that moves it does not compile `dep.cpp`, or does not link.
#[test]
fn a_dependency_that_reads_a_generated_header_holds_its_class() {
    let main = "#include \"lib.h\"\n#include \"gen.h\"\nint dep(old::G &);\n\
        int main() { old::G g; return old::f() + dep(g); }\n";
    let moved =
        format!("{LIB_MOVED}src/m.cpp:\nint main() {{ old::G g; return neu::f() + dep(g); }}\n");
    let units: &[(&str, &[&str])] = &[("src/m.cpp", &[]), ("dep/dep.cpp", &[])];
    for (tag, copy) in [("dependency", "gen"), ("dependency-copy", "dep")] {
        let dep = format!("#include \"@/{copy}/gen.h\"\nint dep(old::G &g) {{ return g.v; }}\n");
        let files = [
            ("src/lib.h", LIB),
            ("src/m.cpp", main),
            ("gen/gen.h", GEN),
            ("dep/gen.h", GEN),
            ("dep/dep.cpp", dep.as_str()),
        ];
        Case { files: &files, units, options: OWNED }.run(tag).published(7, &moved);
    }
}

/// The build writes a header that every command gets with `-include`, for a
/// precompiled header. One reader reads the owned header through it, one directly.
/// An image that moves `f` for the second alone does not compile.
#[test]
fn a_generated_forced_include_holds_what_it_includes() {
    let files = [
        ("src/lib.h", "#pragma once\nnamespace old { int f(); }\n"),
        (
            "src/m.cpp",
            "#include \"lib.h\"\nint other();\nnamespace old { int f() { return 3; } }\n\
          int main() { return old::f() + other(); }\n",
        ),
        ("src/o.cpp", "int other() { return old::f(); }\n"),
        ("gen/pch.h", "#pragma once\n#include \"lib.h\"\n"),
    ];
    let units: &[(&str, &[&str])] =
        &[("src/m.cpp", &[]), ("src/o.cpp", &["-include", "@/gen/pch.h"])];
    Case { files: &files, units, options: &[] }.run("forced").unchanged();
    Case { files: &files, units, options: OWNED }.run("forced-owned").published(
        6,
        "src/lib.h:\nnamespace neu { int f(); }\n\
         src/m.cpp:\nnamespace neu { int f() { return 3; } }\n\
         int main() { return neu::f() + other(); }\n\
         src/o.cpp:\nint other() { return neu::f(); }\n",
    );
}

/// A generated file only includes an owned header, which it enters first or
/// skips. The header is read-only for that reader and stays; with `gen/` owned it
/// moves, and the generated file needs no edit.
#[test]
fn a_generated_file_that_includes_an_owned_header_holds_it() {
    for (tag, first) in [("wraps", ""), ("wraps-skipped", "#include \"x.h\"\n")] {
        let main = format!("{first}#include \"gen.inc\"\nint main() {{ return old::f(); }}\n");
        let files = [
            ("src/lib.h", LIB),
            ("src/x.h", "#pragma once\n#include \"lib.h\"\n"),
            ("src/m.cpp", main.as_str()),
            ("gen/gen.inc", "#include \"x.h\"\n"),
        ];
        Case { files: &files, units: MAIN, options: &[] }.run(tag).unchanged();
        Case { files: &files, units: MAIN, options: OWNED }
            .run(&format!("{tag}-owned"))
            .published(3, &format!("{LIB_MOVED}src/m.cpp:\nint main() {{ return neu::f(); }}\n"));
    }
}

/// A generated header names an owned function, and no edit can reach it. The image
/// is refused. If it were published, `use.h` would not compile.
#[test]
fn a_name_in_a_generated_header_ends_in_conflicts() {
    let files = [
        ("src/lib.h", LIB),
        (
            "src/m.cpp",
            "#include \"lib.h\"\n#include \"use.h\"\n\
          int main() { return old::f() + u(); }\n",
        ),
        ("gen/use.h", "#pragma once\ninline int u() { return old::f(); }\n"),
    ];
    Case { files: &files, units: MAIN, options: &[] }.run("names").conflicts();
    Case { files: &files, units: MAIN, options: OWNED }.run("names-owned").published(
        6,
        &format!(
            "gen/use.h:\ninline int u() {{ return neu::f(); }}\n{LIB_MOVED}\
             src/m.cpp:\nint main() {{ return neu::f() + u(); }}\n"
        ),
    );
}

/// A generated file instantiates an owned template, or befriends an owned class or
/// a member of it. The fold lets the entity move and no edit can reach the name, so
/// the image does not compile. It is refused. With `gen/` owned it is published.
#[test]
fn an_instantiation_or_a_friend_in_a_generated_file_ends_in_conflicts() {
    let lib = "#pragma once\nnamespace old {\n\
        template <class T> int kf(T) { return 2; }\n\
        template <class T> struct KT { int m() { return 1; } };\n\
        struct S { int m() { return 3; } };\n}\n";
    let main = "#include \"lib.h\"\n#include \"use.h\"\n\
        int main() { return old::kf(1) + old::KT<int>().m() + old::S().m(); }\n";
    for (tag, generated) in [
        ("inst-function", "template int old::kf<int>(int);\n"),
        ("inst-class", "template struct old::KT<long>;\n"),
        ("inst-member", "template int old::KT<long>::m();\n"),
        ("inst-unqualified", "namespace old { template int kf<int>(int); }\n"),
        ("friend-class", "struct G { friend struct old::S; };\n"),
        ("friend-member", "struct G { friend int old::S::m(); };\n"),
        ("friend-template", "struct G { friend int old::kf<int>(int); };\n"),
    ] {
        let files = [("src/lib.h", lib), ("src/m.cpp", main), ("gen/use.h", generated)];
        Case { files: &files, units: MAIN, options: &[] }.run(tag).conflicts();
        Case { files: &files, units: MAIN, options: OWNED }.run(&format!("{tag}-owned")).published(
            6,
            &format!(
                "gen/use.h:\n{}src/lib.h:\nnamespace neu {{\nsrc/m.cpp:\n\
                 int main() {{ return neu::kf(1) + neu::KT<int>().m() + neu::S().m(); }}\n",
                generated.replace("old", "neu")
            ),
        );
    }
}

/// A function with C language linkage that an owned file declares first and a
/// generated header again. One read-only declaration is enough: the function stays, and
/// the block is split round it. If a generated macro only spells its name, the declaration
/// is in the owned block and moves with it: no namespace is in the symbol (WP-1075).
#[test]
fn a_c_function_that_a_generated_file_declares_stays() {
    let start = "extern \"C\" int start() { return 1; }\n";
    let main = "int main() { return old::start() + old::f(); }\n";
    let moved = "int main() { return old::start() + neu::f(); }\n";
    let again = format!("#include \"own.h\"\n#include \"gen.h\"\n{start}{main}");
    let files = [
        (
            "src/own.h",
            "#pragma once\nnamespace old { extern \"C\" int start(); inline int f() { return 3; } }\n",
        ),
        ("src/m.cpp", again.as_str()),
        ("gen/gen.h", "#pragma once\nnamespace old { extern \"C\" int start(); }\n"),
    ];
    Case { files: &files, units: MAIN, options: &[] }.run("c-again").published(
        4,
        &format!(
            "src/m.cpp:\n{moved}src/own.h:\nnamespace neu {{ }} namespace old {{ \
             extern \"C\" int start(); }} namespace neu {{ inline int f() {{ return 3; }} }}\n"
        ),
    );
    let block = "namespace old { DECL inline int f() { return 3; } }\n";
    let all = block.replace("old", "neu");
    let moved = main.replace("old", "neu");
    let spelled = format!("#include \"gen.h\"\n{block}{start}{main}");
    let files = [
        ("src/m.cpp", spelled.as_str()),
        ("gen/gen.h", "#pragma once\n#define DECL extern \"C\" int start();\n"),
    ];
    Case { files: &files, units: MAIN, options: &[] }
        .run("c-spelled")
        .published(4, &format!("src/m.cpp:\n{all}{moved}"));
}

/// The owned part of `old::Intrinsic`: the type `ID`, one enumeration and the
/// function that the generated file defines.
const OWN: &str = "#pragma once\nnamespace old {\nint owned_fn();\nnamespace Intrinsic {\n\
    typedef unsigned ID;\nenum IndependentIntrinsics : unsigned { not_intrinsic = 0, abs = 1 };\n\
    ID getForBuiltin(const char *name);\n}\n}\n#include \"IntrinsicsT.h\"\n";
/// The generated enumeration of one target.
const TARGET: &str = "#pragma once\nnamespace old {\nnamespace Intrinsic {\n\
    enum TIntrinsics : unsigned { t_add = 10 };\n}\n}\n";
/// The generated definition, at file scope through the directive of its includer.
const IMPL: &str = "#ifdef GET_FOR_BUILTIN\n\
    Intrinsic::ID Intrinsic::getForBuiltin(const char *name) {\n\
    return *name == 't' ? unsigned(Intrinsic::t_add) : unsigned(Intrinsic::abs);\n}\n#endif\n";

/// WP-379's program. A generated file defines an owned function through
/// `using namespace old;`, and another one adds to the same nested namespace. An
/// image that moves the owned part does not compile: the generated definition
/// finds only one of the two parts. The image is refused.
#[test]
fn a_generated_definition_through_a_directive_ends_in_conflicts() {
    let files = [
        ("src/own.h", OWN),
        (
            "src/m.cpp",
            "#include \"own.h\"\nusing namespace old;\n\
             namespace old { int owned_fn() { return 1; } }\n#define GET_FOR_BUILTIN\n\
             #include \"IntrinsicImpl.inc\"\n#undef GET_FOR_BUILTIN\n\
             int main() { return owned_fn() + int(Intrinsic::getForBuiltin(\"t\")); }\n",
        ),
        ("gen/IntrinsicsT.h", TARGET),
        ("gen/IntrinsicImpl.inc", IMPL),
    ];
    Case { files: &files, units: MAIN, options: &[] }.run("directive").conflicts();
    Case { files: &files, units: MAIN, options: OWNED }.run("directive-owned").published(
        11,
        "gen/IntrinsicsT.h:\nnamespace neu {\n\
         src/m.cpp:\nusing namespace neu;\nnamespace neu { int owned_fn() { return 1; } }\n\
         src/own.h:\nnamespace neu {\n",
    );
}
