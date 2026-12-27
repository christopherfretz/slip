//! Whose names the second judge pairs symbols by
//! (`spec/landed/migrate/WP-852.md`): those of the front end's list for clang,
//! and today's proposals for g++.

use super::emitted_images::{ABSENT, Compiler, clang, compiled_by, gccs};
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::wp584_compilers::{code_at, published};
use super::*;

const JUDGED: &str = "--judged-control";
/// No program of this name exists.
const PLAIN: &str = "/nowhere/bin/clang++";

/// `[readers, not_asked]` of the summary, which the output says too.
fn proposed(summary: &Value, said: &str) -> [u64; 2] {
    let readers = summary.get("emitted_readers").unwrap();
    let without = readers.get("proposed_without_row").unwrap();
    let [by, names] = ["readers", "not_asked"].map(|name| get_u64(without, name).unwrap());
    let line = format!(
        "{names} name(s) of {by} compared reader(s) are proposed without a row of the front end's list: not_asked"
    );
    assert_eq!(said.contains(&line), names > 0, "{said}");
    assert_eq!(by > 0, names > 0, "{without:?}");
    [by, names]
}

fn patch(root: &Path) -> String {
    fs::read_to_string(root.join("final.patch")).unwrap_or_default()
}

/// One header, and a file for each of two compilers. Each reader is compared by
/// its own compiler's names, and none of clang's is a proposal.
#[test]
fn each_command_is_named_by_its_own_compiler() {
    let shared = "#pragma once
namespace legacy { struct S { int v; }; inline int f(S s) { return s.v; } }
";
    let user = "#include \"shared.h\"\nint main() { return legacy::f({7}); }\n";
    let other = "#include \"shared.h\"\nint other() { return legacy::f({8}); }\n";
    let files = [("shared.h", shared), ("other.cpp", other)];
    let clang = clang().path.display().to_string();
    let run = |tag: &str, compiler: Option<&Compiler>| {
        let root = test_root(&format!("wp852-own-compiler-{tag}"));
        let options: (&[&str], &str) = (&[JUDGED], "c++20");
        let (code, said, summary) = run_to_end(&root, "40", user, "", &files, options, |db| {
            let Some(compiler) = compiler else { return };
            let raw = fs::read_to_string(db).unwrap();
            let file = raw.find("other.cpp").unwrap();
            let own = raw[file..].find(&clang).unwrap() + file;
            let (path, rest) = (compiler.path.display(), &raw[own + clang.len()..]);
            fs::write(db, format!("{}{path}{rest}", &raw[..own])).unwrap();
        });
        assert_eq!(code, 0, "{tag}: {said}");
        assert!(patch(&root).contains("namespace acme"), "{tag}: {said}");
        let compared = summary.get("emitted_readers").and_then(|n| get_u64(n, "compared"));
        assert_eq!(compared, Some(2), "{tag}: {said}");
        proposed(&summary, &said)
    };
    assert_eq!(run("clang", None), [0, 0]);
    for gcc in gccs("each_command_is_named_by_its_own_compiler") {
        let [readers, names] = run(gcc.name, Some(&gcc));
        assert_eq!(readers, 1, "{}", gcc.name);
        assert!(names > 0, "{}", gcc.name);
    }
}

/// A program in `root` that is `clang++-19` with `more` words if the file it
/// compiles is an image.
fn clang_for_images(root: &Path, more: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    let program = root.join("clang++-19");
    let text = format!(
        "#!/bin/sh
for word; do
  case $word in *.cpp) grep -q 'namespace acme' \"$word\" && set -- {more} \"$@\" ;; esac
done
exec {} \"$@\"
",
        clang().path.display()
    );
    fs::write(&program, text).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    program.display().to_string()
}

/// Two closures of one signature in a function that moves: in the first form
/// the list settles which is `$_0` and names both, in the second it names
/// neither. The image is published, and one in which the bodies of the two are
/// exchanged is not.
#[test]
fn two_closures_of_a_moving_function_are_not_exchanged() {
    let forms = [
        (
            "listed",
            "return minus([](int x) { return x + FIRST; }(n), [](int x) { return x + SECOND; }(n));",
        ),
        (
            "unsettled",
            "auto a = [](int x) { return x + FIRST; };\nauto b = [](int x) { return x + SECOND; };\nreturn minus(a(n), b(n));",
        ),
    ];
    for (tag, body) in forms {
        let main = format!(
            "#ifndef FIRST
#define FIRST 2
#define SECOND 1
#endif
static int minus(int a, int b) {{ return a - b; }}
namespace legacy {{
int f(int n) {{
{body}
}}
}}
int main() {{ return legacy::f(0) - 1; }}
"
        );
        for (exchanged, more) in [(false, ""), (true, "-DFIRST=1 -DSECOND=2")] {
            let at = format!("wp852-closures-{tag}-{exchanged}");
            let root = test_root(&at);
            let own = clang().path.display().to_string();
            let named = format!("--compiler={own}={}", clang_for_images(&root, more));
            let configure = |db: &Path| compiled_by(db, &own);
            let options: (&[&str], &str) = (&[JUDGED, &named], "c++20");
            let (code, said, summary) = run_to_end(&root, "40", &main, "", &[], options, configure);
            assert_eq!(code, 0, "{at}: {said}");
            assert_eq!(proposed(&summary, &said), [0, 0], "{at}");
            let patch = patch(&root);
            if exchanged {
                assert_eq!(patch, "", "{at}: {said}");
                assert!(said.contains("the compiler emits something else"), "{at}: {said}");
            } else {
                assert!(patch.contains("namespace acme"), "{at}: {said}");
                assert!(rows(&summary, "unconfirmed").is_empty(), "{at}: {said}");
            }
        }
    }
}

/// Without a compiler, or with a clang of another version than the level at
/// which the front end reads the command, no symbol has a name. What the
/// absent compiler would write is not compared; the reader of the other is
/// held for the first symbol that changed.
#[test]
fn a_command_without_a_known_compiler_has_no_names() {
    let main = "namespace legacy { __attribute__((noinline)) int f(int v) { return v; } }
int main() { return legacy::f(7); }
";
    let run = |tag: &str, options: &[&str], compiler: &dyn Fn(&Path) -> String| {
        let root = test_root(&format!("wp852-no-compiler-{tag}"));
        let options = ([&[JUDGED], options].concat(), "c++20");
        let options = (&options.0[..], options.1);
        let configure = |db: &Path| compiled_by(db, &compiler(&root));
        let (code, said, summary) = run_to_end(&root, "40", main, "", &[], options, configure);
        assert_eq!(proposed(&summary, &said), [0, 0], "{tag}");
        (code, said, summary, patch(&root))
    };
    let allowed = format!("--allow-not-compiled={ABSENT}");
    let (code, said, summary, patch) = run("absent", &[&allowed], &|_| ABSENT.into());
    assert_eq!(code, 4, "{said}");
    assert!(patch.contains("namespace acme"), "{said}");
    let [reader] = rows(&summary, "emitted") else { panic!("{summary:?}") };
    assert_eq!(get_str(reader, "result"), Some("not compiled"), "{reader:?}");

    // The front end reads a program without a version at a newer level.
    let named = format!("--compiler={PLAIN}={}", clang().path.display());
    let allowed = format!("--allow-not-compiled={PLAIN}");
    let (code, said, summary, patch) = run("level", &[&named, &allowed], &|_| PLAIN.into());
    assert_eq!((code, patch.as_str()), (0, ""), "{said}");
    let [reader] = rows(&summary, "unconfirmed") else { panic!("{summary:?}") };
    let why = get_str(reader, "reason").unwrap();
    assert!(why.ends_with("the front end has no name for the symbol"), "{why}");
}

/// How a program of [`three_programs_that_were_held_once`] ends.
#[derive(Debug, PartialEq)]
enum End {
    Published,
    /// Nothing is: the reader is held for a symbol that begins so.
    Held(&'static str),
}
use End::{Held, Published};

const PAIR: &str = "namespace acme {\nstruct T { T() {} };\n}\n";
const PAIR_GET: &str = "std::pair<legacy::S, acme::T> get() { return {}; }
int main() { return get().first.id + legacy::Other().id - 1; }
";

/// Small programs whose symbols of the standard library hold a name that moves
/// and the destination. The ends are those of before the list was read.
#[test]
fn three_programs_that_were_held_once() {
    let moves = format!(
        "#include <t.h>
#include <utility>
namespace legacy {{
struct S {{ int id = 0; }};
struct Other {{ int id = 1; }};
}}
{PAIR_GET}"
    );
    let stays = moves.replace("namespace legacy {\n", "namespace legacy {\nusing acme::T;\n");
    let base = "namespace acme {\nstruct Base { virtual ~Base() {} };\n}\n";
    let unique = "#include <memory>
#include <t.h>
namespace legacy {
struct D : acme::Base {};
struct Other { int id = 1; };
}
std::unique_ptr<acme::Base> make() { return std::unique_ptr<legacy::D>(new legacy::D); }
int main() { return make() ? legacy::Other().id - 1 : 1; }
";
    let compilers = || {
        let own = gccs("three_programs_that_were_held_once");
        [clang()].into_iter().chain(own.into_iter().filter(|c| c.name == "gcc-13"))
    };
    for compiler in compilers() {
        let gcc = compiler.name != "clang";
        for (tag, dep, main, policy, end) in [
            (
                "pair-moves",
                PAIR,
                &*moves,
                "",
                if gcc { Held("_ZNSt4pairIN4acme1SENS0_1TEEC1") } else { Published },
            ),
            (
                "unique-moves",
                base,
                unique,
                "",
                if gcc {
                    Held("_ZNSt5tupleIJPN4acme1DESt14default_deleteIS1_EEEC1")
                } else {
                    Published
                },
            ),
            ("pair-stays-using", PAIR, &stays, "stay legacy::S\n", Published),
        ] {
            let at = format!("wp852-{tag}-{}", compiler.name);
            let root = test_root(&at);
            let files = [("dep/t.h", dep)];
            let options: (&[&str], &str) = (&[JUDGED], "c++17");
            let configure = |db: &Path| {
                compiled_by(db, compiler.path.to_str().unwrap());
                let raw = fs::read_to_string(db).unwrap();
                let src = db.parent().unwrap().display();
                let own = format!("\"-I{src}\"");
                assert!(raw.contains(&own), "{raw}");
                fs::write(db, raw.replace(&own, &format!("\"-I{src}/dep\""))).unwrap();
            };
            let (code, said, summary) =
                run_to_end(&root, "40", main, policy, &files, options, configure);
            assert_eq!(code, 0, "{at}: {said}");
            let patch = patch(&root);
            match (end, rows(&summary, "unconfirmed")) {
                (Published, []) => {
                    assert!(patch.contains("namespace acme"), "{at}: {said}");
                    let files = [root.join("src/m.cpp"), published(&root)];
                    let include = format!("-I{}/src/dep", root.display());
                    for file in files {
                        let mut build = (compiler.build)();
                        build.arg(&include);
                        let code = code_at("c++17", &root, build, &file);
                        assert_eq!(code, Some(0), "{at}: {}", file.display());
                    }
                }
                (Held(symbol), [reader]) => {
                    assert_eq!(patch, "", "{at}");
                    let why = get_str(reader, "reason").unwrap();
                    let none = "the front end has no name for the symbol";
                    assert!(why.ends_with(none), "{at}: {why}");
                    let first = get_str(reader, "first").unwrap();
                    assert!(first.starts_with(symbol), "{at}: {first}");
                }
                (end, held) => panic!("{at}: {end:?}, {held:?}: {said}"),
            }
        }
    }
}
