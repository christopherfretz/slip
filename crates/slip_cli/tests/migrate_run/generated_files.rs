//! Files that the project's own build writes (`build/`), on the one pass.
use super::wp463_ladders::rows;
use super::*;

const KIT: [&str; 5] =
    ["--judged-control", "--closed-world", "--outcome-digest", "only", "--unlisted-readonly"];

/// A program: its files, its units with their flags (an `@` is the root of the
/// tree), and what is owned beside `src/`.
struct Case<'a> {
    files: &'a [(&'a str, &'a str)],
    units: &'a [(&'a str, &'a [&'a str])],
    owned: &'a [&'a str],
}

struct Ran {
    tag: String,
    root: PathBuf,
    _scratch: case_scratch::Scratch,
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
        let argv = |(file, flags): &(&str, &[&str])| -> Vec<String> {
            let flags = flags.iter().map(|f| f.replace('@', &at));
            ["-std=c++20".to_owned(), format!("-I{at}/src"), format!("-I{at}/build")]
                .into_iter()
                .chain(flags)
                .chain([format!("{at}/{file}")])
                .collect()
        };
        let compiler = oracle::oracle().as_command_word().to_str().unwrap().to_owned();
        let entries: Vec<_> = self
            .units
            .iter()
            .map(|unit| {
                let words = [vec![compiler.clone(), "-c".to_owned()], argv(unit)].concat();
                let words: Vec<_> = words.iter().map(|w| format!("\"{w}\"")).collect();
                format!(
                    "{{\"directory\": \"{at}\", \"file\": \"{at}/{}\", \"arguments\": [{}]}}",
                    unit.0,
                    words.join(", ")
                )
            })
            .collect();
        let db = root.join("compile_commands.json");
        fs::write(&db, format!("[{}]", entries.join(",\n"))).unwrap();
        let mut args = os(&["migrate", "run", "--from", "old", "--to", "neu", "-j", "1"]);
        args.extend(os(&KIT));
        for owned in ["src"].iter().chain(self.owned) {
            args.extend(["--owned".into(), root.join(owned).into()]);
        }
        let [patch, vfs, summary] = ["final.patch", "vfs.json", "summary.json"].map(|f| root.join(f));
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
        let (code, out, err) = run_slip_env(&args, None);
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
                let out = clang.args(argv(unit)).arg("-c").arg("-o").arg(&object).output().unwrap();
                let said = String::from_utf8_lossy(&out.stderr);
                assert!(out.status.success(), "{tag}: {}: {said}\n{patch:?}", unit.0);
                objects.push(object);
            }
            let program = root.join("program");
            let out = oracle::oracle().link().args(objects).arg("-o").arg(&program).output().unwrap();
            let said = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{tag}: {said}\n{patch:?}");
            proc::program(program).status().unwrap().code()
        };
        let published = patch.as_ref().is_some_and(|p| !p.is_empty());
        let values = [value(None), if published { value(Some(&vfs)) } else { None }];
        Ran { tag: tag.into(), root, _scratch: scratch, code, out, summary, patch, values }
    }
}

const LIB: &str = "#pragma once\nnamespace old { inline int f() { return 3; } }\n";
const GEN: &str = "#pragma once\nnamespace old { struct G { int v = 4; }; }\n";
const MAIN: &str = "#include \"lib.h\"\n#include \"gen.h\"\nint main() { old::G g; return g.v + old::f(); }\n";

#[test]
fn explore() {
    let main: &[(&str, &[&str])] = &[("src/m.cpp", &[])];
    let cases: &[(&str, Case<'_>)] = &[
        ("declares", Case { files: &[("src/lib.h", LIB), ("src/m.cpp", MAIN), ("build/gen.h", GEN)], units: main, owned: &[] }),
        ("declares-owned", Case { files: &[("src/lib.h", LIB), ("src/m.cpp", MAIN), ("build/gen.h", GEN)], units: main, owned: &["build"] }),
        ("fragment", Case { files: &[
            ("src/x.h", "#pragma once\nnamespace old {\n#include \"XGen.inc\"\ninline int f() { return 3; }\n}\n"),
            ("src/m.cpp", "#include \"x.h\"\nint main() { old::G g; return g.v + old::f(); }\n"),
            ("build/XGen.inc", "struct G { int v = 4; };\n")], units: main, owned: &[] }),
        ("fragment-only", Case { files: &[
            ("src/x.h", "#pragma once\nnamespace old {\n#include \"XGen.inc\"\n}\n"),
            ("src/lib.h", LIB),
            ("src/m.cpp", "#include \"x.h\"\n#include \"lib.h\"\nint main() { old::G g; return g.v + old::f(); }\n"),
            ("build/XGen.inc", "struct G { int v = 4; };\n")], units: main, owned: &[] }),
        ("unity", Case { files: &[("src/lib.h", LIB),
            ("src/a.cpp", "#include \"lib.h\"\nnamespace old { int use() { return f(); } }\nint main() { return old::use(); }\n"),
            ("build/unity.cpp", "#include \"@/src/a.cpp\"\n")], units: &[("build/unity.cpp", &[])], owned: &[] }),
        ("unity-owned", Case { files: &[("src/lib.h", LIB),
            ("src/a.cpp", "#include \"lib.h\"\nnamespace old { int use() { return f(); } }\nint main() { return old::use(); }\n"),
            ("build/unity.cpp", "#include \"@/src/a.cpp\"\n")], units: &[("build/unity.cpp", &[])], owned: &["build"] }),
        ("dependency-source", Case { files: &[("src/lib.h", LIB), ("build/gen.h", GEN),
            ("src/m.cpp", "#include \"lib.h\"\n#include \"gen.h\"\nint dep();\nint main() { old::G g; return g.v + old::f() + dep(); }\n"),
            ("dep/dep.cpp", "#include \"gen.h\"\nint dep() { old::G g; return g.v; }\n")], units: &[("src/m.cpp", &[]), ("dep/dep.cpp", &[])], owned: &["build"] }),
        ("installed-copy", Case { files: &[("src/lib.h", LIB), ("build/gen.h", GEN), ("dep/gen.h", GEN),
            ("src/m.cpp", "#include \"lib.h\"\n#include \"gen.h\"\nint dep(old::G &);\nint main() { old::G g; return old::f() + dep(g); }\n"),
            ("dep/dep.cpp", "#include \"@/dep/gen.h\"\nint dep(old::G &g) { return g.v; }\n")], units: &[("src/m.cpp", &[]), ("dep/dep.cpp", &[])], owned: &["build"] }),
        ("pch", Case { files: &[("src/lib.h", LIB), ("build/pch.h", "#pragma once\n#include \"lib.h\"\n"),
            ("src/m.cpp", "#include \"lib.h\"\nint other();\nint main() { return old::f() + other(); }\n"),
            ("src/o.cpp", "int other() { return old::f(); }\n")], units: &[("src/m.cpp", &[]), ("src/o.cpp", &["-include", "@/build/pch.h"])], owned: &[] }),
        ("wraps", Case { files: &[("src/lib.h", LIB), ("build/gen.inc", "#include \"lib.h\"\n"),
            ("src/m.cpp", "#include \"gen.inc\"\nint main() { return old::f(); }\n")], units: main, owned: &[] }),
        ("wraps-skipped", Case { files: &[("src/lib.h", LIB), ("src/x.h", "#pragma once\n#include \"lib.h\"\n"), ("build/gen.inc", "#include \"x.h\"\n"),
            ("src/m.cpp", "#include \"x.h\"\n#include \"gen.inc\"\nint main() { return old::f(); }\n")], units: main, owned: &[] }),
        ("names", Case { files: &[("src/lib.h", "#pragma once\nnamespace old { inline int f() { return 3; } inline int h() { return 5; } }\n"), ("build/use.h", "#pragma once\ninline int u() { return old::f(); }\n"),
            ("src/m.cpp", "#include \"lib.h\"\n#include \"use.h\"\nint main() { return old::f() + old::h() + u(); }\n")], units: main, owned: &[] }),
        ("c-linkage", Case { files: &[("src/own.h", "#pragma once\nnamespace old { extern \"C\" int start(); inline int f() { return 3; } }\n"), ("build/gen.h", "#pragma once\nnamespace old { extern \"C\" int start(); }\n"),
            ("src/m.cpp", "#include \"own.h\"\n#include \"gen.h\"\nextern \"C\" int start() { return 1; }\nint main() { return old::start() + old::f(); }\n")], units: main, owned: &[] }),
        ("c-linkage-macro", Case { files: &[("build/gen.h", "#pragma once\n#define DECL extern \"C\" int start();\n"),
            ("src/m.cpp", "#include \"gen.h\"\nnamespace old { DECL inline int f() { return 3; } }\nextern \"C\" int start() { return 1; }\nint main() { return old::start() + old::f(); }\n")], units: main, owned: &[] }),
        ("link", Case { files: &[("src/lib.h", LIB), ("dep/gen.h", GEN), ("build/gen.h", "-> dep/gen.h"), ("src/m.cpp", MAIN)], units: main, owned: &["build"] }),
    ];
    for (tag, case) in cases {
        let r = case.run(tag);
        eprintln!("=== {tag} code {} values {:?}\n{}\nstop {:?} plan {:?}\n{}", r.code, r.values, r.out, get_str(&r.summary, "stop_reason"), get_str(&r.summary, "plan_state"), r.patch.as_deref().unwrap_or("NO PATCH"));
        let _ = (&r.tag, &r.root, rows as usize);
    }
}
