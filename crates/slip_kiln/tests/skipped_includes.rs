//! `Inclusions::skipped_incs` and `Inclusions::in_compiler_header` through
//! real parses (`spec/landed/verify/WP-242.md`): the file each skipped
//! `#include` or `#embed` names, and whether the file that holds it is a
//! header of the C++ library or of the compiler, by the search directory it
//! was found through and who added that directory. Never by its path.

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
    /// flag being the root: the holding file, the operand (after `#embed `
    /// for one), what it names and whether the holding file is a header of
    /// the C++ library or of the compiler.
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
                        other => format!("{other:?}"),
                    };
                    let written = format!("{}{}", if x.embed { "#embed " } else { "" }, x.written);
                    (file, written, target, inc.in_compiler_header(x))
                })
                .collect::<Vec<_>>()
        })
        .unwrap();
        assert_eq!(shard.outcome.status, Status::Ok, "{flags:?}: {:?}", shard.outcome);
        rows.unwrap()
    }
}

// What each operand names: a file the unit read, one it did not, none, a
// macro, `#include_next`, groups in groups, and an `#embed` of each through
// its own search directories. A taken directive has no row. Nor has an operand
// that Kiln records as malformed: none of those here names a file.
// A header name that a macro closes is malformed for Kiln too, and does name one:
// `known_wrong_a_header_name_that_a_macro_closes_is_not_judged_open_world`.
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
                 #include <none.h>\n#include NAME\n#embed \"read.h\"\n\
                 #embed <unread.h> limit(1)\n#embed \"none.h\"\n#embed NAME\n#embed\n#include\n\
                 #include \"read.h\n#include <>\n#include (NAME)\n\
                 #include_next <dep.h>\n#ifdef X\n#import \"../inc/unread.h\"\n#endif\n#endif\n",
            ),
            ("a.cpp", "#include <dep.h>\n"),
        ],
    );
    for std in STANDARDS {
        let rows = d.skipped(std, &["-I@/inc", "-I@/late", "--embed-dir=@/inc"]);
        let got: Vec<_> = rows.iter().map(|(f, w, t, _)| (&**f, &**w, &**t)).collect();
        let at = "late/dep.h";
        assert_eq!(
            got,
            [
                (at, "\"read.h\"", "found: inc/read.h"),
                (at, "<unread.h>", "found, not read: inc/unread.h"),
                (at, "<none.h>", "Missing"),
                (at, "NAME", "Computed"),
                (at, "#embed \"read.h\"", "found: inc/read.h"),
                (at, "#embed <unread.h>", "found, not read: inc/unread.h"),
                (at, "#embed \"none.h\"", "Missing"),
                (at, "#embed NAME", "Computed"),
                (at, "<dep.h>", "Missing"),
                (at, "\"../inc/unread.h\"", "found, not read: inc/unread.h"),
            ],
            "{std}"
        );
    }
}

/// What a command of [`toolchain_tree`] needs to see its toolchain.
const SYSTEM: [&str; 3] =
    ["--target=x86_64-linux-gnu", "--sysroot=@/sys", "-resource-dir=@/resource"];

/// A sysroot with a GCC installation, a resource directory, and a dependency
/// beside them. Every header holds the same skipped `#include "config.h"`.
fn toolchain_tree(name: &str) -> Dir {
    const SKIPPED: &str = "#if 0\n#include \"config.h\"\n#endif\n";
    let nested = format!("#include \"beside.h\"\n{SKIPPED}");
    let main = "#include <api.h>\n#include <standard>\n#include <multi.h>\n#include <compiler.h>\n\
                #include <clib.h>\n#include <local.h>\n";
    Dir::new(
        name,
        &[
            ("sys/usr/lib/gcc/x86_64-linux-gnu/14/crtbegin.o", ""),
            ("sys/usr/include/c++/14/standard", &nested),
            ("sys/usr/include/c++/14/beside.h", SKIPPED),
            ("sys/usr/include/x86_64-linux-gnu/c++/14/multi.h", SKIPPED),
            ("sys/usr/include/clib.h", SKIPPED),
            ("sys/usr/local/include/local.h", SKIPPED),
            ("resource/include/compiler.h", SKIPPED),
            ("dep/api.h", &nested),
            ("dep/beside.h", SKIPPED),
            ("a.cpp", main),
        ],
    )
}

// The word is the search directory's origin: a directory the driver added
// for the C++ library or the compiler against one the command line names, in
// every spelling the command line has for it. `/usr/include` and
// `/usr/local/include` are the driver's too, but any package installs there.
#[test]
fn only_a_directory_of_the_cxx_library_or_the_compiler_counts() {
    let d = toolchain_tree("skipped-includes-origins");
    let cases: [&[&str]; 4] = [
        &["-isystem", "@/dep"],
        &["-I@/dep"],
        &["-idirafter", "@/dep"],
        &["-cxx-isystem", "@/dep"],
    ];
    for std in STANDARDS {
        for flags in cases {
            let flags: Vec<&str> = SYSTEM.iter().chain(flags).copied().collect();
            let rows = d.skipped(std, &flags);
            let got: Vec<_> = rows.iter().map(|(f, _, t, own)| (&**f, &**t, *own)).collect();
            assert_eq!(
                got,
                [
                    ("dep/beside.h", "Missing", false),
                    ("dep/api.h", "Missing", false),
                    ("sys/usr/include/c++/14/beside.h", "Missing", true),
                    ("sys/usr/include/c++/14/standard", "Missing", true),
                    ("sys/usr/include/x86_64-linux-gnu/c++/14/multi.h", "Missing", true),
                    ("resource/include/compiler.h", "Missing", true),
                    ("sys/usr/include/clib.h", "Missing", false),
                    ("sys/usr/local/include/local.h", "Missing", false),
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
    const MULTI: &str = "@/sys/usr/include/x86_64-linux-gnu/c++/14";
    let d = toolchain_tree("skipped-includes-standard-directory");
    let cases: &[(&[&str], bool)] = &[
        (&["-isystem", CXX], false),
        (&["-I", CXX], true),
        (&["-nostdinc++", "-isystem", CXX, "-isystem", MULTI], false),
        (&["-nostdinc++", "-I", CXX, "-I", MULTI], false),
        (&["-isystem", "@/sys/usr/include"], true),
    ];
    for std in STANDARDS {
        for (more, standard) in cases {
            let flags = SYSTEM.iter().chain(&["-isystem", "@/dep"]).chain(*more).copied();
            let rows = d.skipped(std, &flags.collect::<Vec<_>>());
            let of = |file: &str| {
                let row = rows.iter().find(|r| r.0.ends_with(file));
                row.unwrap_or_else(|| panic!("{file}: {rows:?}")).3
            };
            let got = (of("14/standard"), of("14/beside.h"), of("clib.h"), of("dep/api.h"));
            assert_eq!(got, (*standard, *standard, false, false), "{std} {more:?}");
        }
    }
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
