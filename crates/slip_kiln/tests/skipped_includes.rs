//! `Inclusions::skipped_incs` and `Inclusions::in_toolchain_file` through
//! real parses (`spec/landed/verify/WP-242.md`): the file each skipped
//! `#include` names, and whether the file that holds it is one of the
//! toolchain's, by the search directory it was found through and who added
//! that directory. Never by its path.

mod common;

use slip_kiln::inclusions::SkippedTarget;
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

struct Dir {
    root: case_scratch::Scratch,
}

impl Dir {
    fn new(name: &str, files: &[(&str, &str)]) -> Dir {
        let root = case_scratch::Scratch::from_root(common::work_root, name)
            .unwrap()
            .canonicalized()
            .unwrap();
        for (rel, text) in files {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, text).unwrap();
        }
        Dir { root }
    }

    /// Every skipped include of `clang++ -std=<std> <flags> a.cpp`, `@` in a
    /// flag being the root: the holding file, the operand, what it names and
    /// whether the holding file is the toolchain's.
    fn skipped(&self, std: &str, flags: &[&str]) -> Vec<(String, String, String, bool)> {
        let root = self.root.to_str().unwrap();
        let main = format!("{root}/a.cpp").into_bytes();
        let mut argv = vec![b"clang++".to_vec(), format!("-std={std}").into_bytes()];
        argv.extend(flags.iter().map(|f| f.replace('@', root).into_bytes()));
        argv.push(main.clone());
        let command = Command { directory: root.as_bytes().to_vec(), argv, env: vec![] };
        let observer = Observer {
            id: command.observer_id(),
            command,
            language: Language::Cxx,
            main: FileRef { path: main, size: 0, content: Digest([0; 32]) },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        };
        let mut options = ParseOptions::default();
        options.pp_record = true;
        options.lookups = true;
        options.resolve_skipped_includes = true;
        let (shard, rows) = parse_observer_with(&observer, Phase::Verify, 0, options, |unit| {
            let inc = unit.inclusions().unwrap();
            let short = |p: &[u8]| {
                let p = String::from_utf8(p.to_vec()).unwrap();
                p.strip_prefix(root).map_or(p.clone(), |p| p.trim_start_matches('/').to_owned())
            };
            inc.skipped_incs
                .iter()
                .map(|x| {
                    let file = x.file.and_then(|f| unit.real_path(f)).map(short).unwrap();
                    let target = match x.target {
                        SkippedTarget::Found(f) => match unit.identified_path(f) {
                            Some(path) => format!("found, not read: {}", short(&path.unwrap())),
                            None => format!("found: {}", short(unit.real_path(f).unwrap())),
                        },
                        SkippedTarget::Missing => "Missing".to_owned(),
                        SkippedTarget::Computed { group: Some(_) } => "Computed".to_owned(),
                        other => format!("{other:?}"),
                    };
                    (file, x.written.to_string(), target, inc.in_toolchain_file(x))
                })
                .collect::<Vec<_>>()
        })
        .unwrap();
        assert_eq!(shard.outcome.status, Status::Ok, "{flags:?}: {:?}", shard.outcome);
        rows.unwrap()
    }
}

// What each operand names: a file the unit read, one it did not, none, a
// macro, `#include_next`, groups in groups. `#embed` and a taken directive
// have no row. Nor has a malformed operand in any of its forms: Kiln records
// it as one, apart from a macro, and no build finds a file for it.
#[test]
fn a_skipped_include_names_the_file_the_front_end_finds() {
    let d = Dir::new(
        "skipped-includes-targets",
        &[
            ("inc/read.h", ""),
            ("inc/unread.h", ""),
            ("inc/dep.h", "#include_next <dep.h>\n"),
            (
                "late/dep.h",
                "#include \"read.h\"\n#if 0\n#include \"read.h\"\n#include <unread.h>\n\
                 #include <none.h>\n#include NAME\n#embed \"read.h\"\n#include\n\
                 #include \"read.h\n#include <>\n#include (NAME)\n\
                 #include_next <dep.h>\n#ifdef X\n#import \"../inc/unread.h\"\n#endif\n#endif\n",
            ),
            ("a.cpp", "#include <dep.h>\n"),
        ],
    );
    for std in STANDARDS {
        let rows = d.skipped(std, &["-I@/inc", "-I@/late"]);
        let got: Vec<_> = rows.iter().map(|(f, w, t, _)| (&**f, &**w, &**t)).collect();
        let at = "late/dep.h";
        assert_eq!(
            got,
            [
                (at, "\"read.h\"", "found: inc/read.h"),
                (at, "<unread.h>", "found, not read: inc/unread.h"),
                (at, "<none.h>", "Missing"),
                (at, "NAME", "Computed"),
                (at, "<dep.h>", "Missing"),
                (at, "\"../inc/unread.h\"", "found, not read: inc/unread.h"),
            ],
            "{std}"
        );
    }
}

/// A sysroot with a GCC installation, and a dependency beside it. Every
/// header holds the same skipped `#include "config.h"`.
fn toolchain_tree(name: &str) -> Dir {
    const SKIPPED: &str = "#if 0\n#include \"config.h\"\n#endif\n";
    let nested = format!("#include \"beside.h\"\n{SKIPPED}");
    Dir::new(
        name,
        &[
            ("sys/usr/lib/gcc/x86_64-linux-gnu/14/crtbegin.o", ""),
            ("sys/usr/include/c++/14/standard", &nested),
            ("sys/usr/include/c++/14/beside.h", SKIPPED),
            ("sys/usr/include/x86_64-linux-gnu/c++/14/multi.h", SKIPPED),
            ("sys/usr/include/clib.h", SKIPPED),
            ("dep/api.h", &nested),
            ("dep/beside.h", SKIPPED),
            ("a.cpp", "#include <api.h>\n#include <standard>\n#include <clib.h>\n"),
        ],
    )
}

// The toolchain's word is the search directory's origin: a directory the
// driver added against one the command line names, in every spelling the
// command line has for it.
#[test]
fn only_a_directory_the_driver_adds_is_the_toolchains() {
    const SYS: &[&str] = &["--target=x86_64-linux-gnu", "--sysroot=@/sys"];
    let d = toolchain_tree("skipped-includes-origins");
    // The command line, and whether `standard` (with the header beside it)
    // and `clib.h` are the toolchain's. `api.h` never is.
    let cases: &[(&[&str], bool, bool)] = &[
        (&["-isystem", "@/dep"], true, true),
        (&["-I@/dep"], true, true),
        (&["-idirafter", "@/dep"], true, true),
        (&["-cxx-isystem", "@/dep"], true, true),
    ];
    for std in STANDARDS {
        for (flags, standard, clib) in cases {
            let flags: Vec<&str> = SYS.iter().chain(*flags).copied().collect();
            let rows = d.skipped(std, &flags);
            let got: Vec<_> = rows.iter().map(|(f, _, t, tool)| (&**f, &**t, *tool)).collect();
            assert_eq!(
                got,
                [
                    ("dep/beside.h", "Missing", false),
                    ("dep/api.h", "Missing", false),
                    ("sys/usr/include/c++/14/beside.h", "Missing", *standard),
                    ("sys/usr/include/c++/14/standard", "Missing", *standard),
                    ("sys/usr/include/clib.h", "Missing", *clib),
                ],
                "{std} {flags:?}"
            );
        }
    }
}

// A command that names the standard library's own directory. `-isystem` of a
// directory the driver adds too: the first one stays, which is the command
// line's. `-I` of a system directory is dropped for the driver's (as clang
// does). Under `-nostdinc++` only the command line's is left.
#[test]
fn a_standard_library_directory_on_the_command_line_is_the_command_lines() {
    const CXX: &str = "@/sys/usr/include/c++/14";
    let d = toolchain_tree("skipped-includes-standard-directory");
    let base = ["--target=x86_64-linux-gnu", "--sysroot=@/sys", "-isystem", "@/dep"];
    let cases: &[(&[&str], bool, bool)] = &[
        (&["-isystem", CXX], false, true),
        (&["-I", CXX], true, true),
        (&["-nostdinc++", "-isystem", CXX], false, true),
        (&["-nostdinc++", "-I", CXX], false, true),
        (&["-isystem", "@/sys/usr/include"], true, false),
    ];
    for std in STANDARDS {
        for (more, standard, clib) in cases {
            let flags: Vec<&str> = base.iter().chain(*more).copied().collect();
            let rows = d.skipped(std, &flags);
            let of = |file: &str| {
                let row = rows.iter().find(|r| r.0.ends_with(file));
                row.unwrap_or_else(|| panic!("{file}: {rows:?}")).3
            };
            let got = (of("14/standard"), of("14/beside.h"), of("clib.h"), of("dep/api.h"));
            assert_eq!(got, (*standard, *standard, *clib, false), "{std} {more:?}");
        }
    }
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
