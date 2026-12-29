//! Whose names the second judge pairs symbols by
//! (`spec/landed/migrate/WP-852.md`): those of the front end's list, and for g++
//! also proposals.

use super::emitted_images::{ABSENT, Compiler, clang, compiled_by, gccs};
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::wp584_compilers::{code_at, published};
use super::*;

const JUDGED: &str = "--judged-control";
/// No program of this name exists.
const PLAIN: &str = "/nowhere/bin/clang++";

/// The readers with proposed names of the summary, and how many names these
/// are, which the output says too.
fn proposed(summary: &Value, said: &str) -> [u64; 2] {
    let readers = summary.get("emitted_readers").unwrap();
    let without = readers.get("proposed_without_row").unwrap();
    let keys = ["readers", "not_asked", "not_listed"];
    let [by, of_classes, unlisted] = keys.map(|name| get_u64(without, name).unwrap());
    let names = of_classes + unlisted;
    let line = format!(
        "{names} name(s) of {by} compared reader(s) are proposed without a row of the front end's list: not_asked {of_classes}, not_listed {unlisted}"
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
/// absent compiler would write is not compared. For the other the symbols that
/// changed are paired by their order (WP-862 §1), here the one.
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
    assert_eq!(code, 4, "{said}");
    assert!(patch.contains("namespace acme"), "{said}");
    let [reader] = rows(&summary, "emitted") else { panic!("{summary:?}") };
    assert_eq!(get_str(reader, "result"), Some("equal"), "{reader:?}");
    let by_order = summary.get("emitted_readers").unwrap().get("paired_by_order").unwrap();
    assert_eq!(get_u64(by_order, "pairs"), Some(1), "{by_order:?}");
}

const PAIR: &str = "namespace acme {\nstruct T { T() {} };\n}\n";
const PAIR_GET: &str = "std::pair<legacy::S, acme::T> get() { return {}; }
int main() { return get().first.id + legacy::Other().id - 1; }
";

/// Small programs whose symbols of the standard library hold a name that moves
/// and the destination. All are published: with g++ the constructors of the
/// first two are paired by their order (WP-862 §1).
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
        for (tag, dep, main, policy) in [
            ("pair-moves", PAIR, &*moves, ""),
            ("unique-moves", base, unique, ""),
            ("pair-stays-using", PAIR, &stays, "stay legacy::S\n"),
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
            assert!(rows(&summary, "unconfirmed").is_empty(), "{at}: {said}");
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
    }
}

/// WP-941: a compiler that keeps two values in each other's register for the image. The
/// reader is accepted, its row lists the body with the registers, and the summary and
/// the output count it. With one place that does not follow nothing is published.
#[test]
fn wp941_a_body_with_two_registers_exchanged_is_accepted_and_listed() {
    use std::os::unix::fs::PermissionsExt;
    let main = "long h(long);
long k(long, long, long);
namespace legacy { long f() {
  long x = h(1), y = h(2), z = h(3);
  k(x, y, z);
  return k(z, x, y) + x - y;
} }
int main() { return legacy::f() != 0; }
";
    let [one, two] = if cfg!(target_arch = "x86_64") { ["%rbx", "%r12"] } else { ["x19", "x20"] };
    // The lines of the frame go by the register.
    let exchange = format!("/push|pop|cfi|\\[sp/!{{s/{one}/~/g;s/{two}/{one}/g;s/~/{two}/g}}");
    for gcc in gccs("wp941_a_body_with_two_registers_exchanged_is_accepted_and_listed") {
        for (tag, more) in
            [("all", String::new()), ("one-less", format!(";0,/{two}, /s//{one}, /"))]
        {
            let at = format!("wp941-{}-{tag}", gcc.name);
            let root = test_root(&at);
            let program = root.join("exchanging-g++");
            let text = format!(
                "#!/bin/sh
image= out= next=
for word; do
  [ -n \"$next\" ] && out=$word
  next=
  case $word in
    *.cpp) grep -q 'namespace acme' \"$word\" && image=1 ;;
    -o) next=1 ;;
  esac
done
{} \"$@\" || exit
case \"$*\" in *' -S '*) [ -z \"$image\" ] || sed -E -i '{exchange}{more}' \"$out\" ;; esac
",
                gcc.path.display()
            );
            fs::write(&program, text).unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
            let own = gcc.path.display().to_string();
            let named = format!("--compiler={own}={}", program.display());
            let configure = |db: &Path| {
                compiled_by(db, &own);
                let raw = fs::read_to_string(db).unwrap();
                fs::write(
                    db,
                    raw.replacen(&format!("\"{own}\""), &format!("\"{own}\",\"-O2\""), 1),
                )
                .unwrap();
            };
            let options: (&[&str], &str) = (&[JUDGED, &named], "c++20");
            let (code, said, summary) = run_to_end(&root, "40", main, "", &[], options, configure);
            let counted = summary.get("emitted_readers").unwrap();
            let count = get_u64(counted, "register_exchanges");
            if tag != "all" {
                assert_eq!((patch(&root), count), (String::new(), Some(0)), "{at}: {said}");
                assert!(said.contains("the compiler emits something else"), "{at}: {said}");
                continue;
            }
            assert_eq!((code, count), (0, Some(1)), "{at}: {said}");
            assert!(patch(&root).contains("namespace acme"), "{at}: {said}");
            assert!(said.contains("accepted 1 compiled body(s) in 1 reader(s)"), "{at}: {said}");
            let [reader] = rows(&summary, "emitted") else { panic!("{summary:?}") };
            let [body] = rows(reader, "register_exchanges") else { panic!("{reader:?}") };
            assert_eq!(get_str(body, "entity"), Some("_ZN4acme1fEv"), "{at}");
            let pair = |row| [get_str(row, "before").unwrap(), get_str(row, "after").unwrap()];
            let mut pairs: Vec<_> = rows(body, "registers").iter().map(pair).collect();
            pairs.sort_unstable();
            let mut both = [[one, two], [two, one]];
            both.sort_unstable();
            assert_eq!(pairs, both, "{at}");
        }
    }
}
