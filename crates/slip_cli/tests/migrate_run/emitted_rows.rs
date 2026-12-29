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
pub(super) fn clang_for_images(root: &Path, more: &str) -> String {
    for_images(root, "clang++-19", &clang(), more)
}

/// The same of `compiler`, called `name`.
fn for_images(root: &Path, name: &str, compiler: &Compiler, more: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    let program = root.join(name);
    let text = format!(
        "#!/bin/sh
for word; do
  case $word in *.cpp) grep -q 'namespace acme' \"$word\" && set -- {more} \"$@\" ;; esac
done
exec {} \"$@\"
",
        compiler.path.display()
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
    let _back_out = back_out::back_out();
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

const READING: &str = "#ifdef WRONG
typedef void P;
#else
typedef int P;
#endif
const char *volatile last;
";
const READS: &str = "namespace legacy { int run() { P *p = nullptr;
  last = which(p); return last[1] == 'a' ? 7 : 50; } }
int main() { return legacy::run(); }
";

/// Runs `main` with a compiler that reads the image with `-DWRONG`, which the
/// front end does not see. The reason if nothing is published, and else the value
/// of the image.
fn read_wrongly(tag: &str, main: &str, compiler: &Compiler, level: &str) -> Result<i32, String> {
    let _back_out = back_out::back_out();
    let at = format!("wp915-{tag}-{}{level}", compiler.name);
    let root = test_root(&at);
    let own = compiler.path.display().to_string();
    let name = compiler.path.file_name().unwrap().to_str().unwrap();
    let named = format!("--compiler={own}={}", for_images(&root, name, compiler, "-DWRONG"));
    let options: (&[&str], &str) = (&[JUDGED, &named], "c++20");
    let (code, said, summary) = run_to_end(&root, "40", main, "", &[], options, |db| {
        compiled_by(db, &own);
        let raw = fs::read_to_string(db).unwrap();
        fs::write(db, raw.replace("-std=c++20", &format!("-std=c++20\",\"{level}"))).unwrap();
    });
    assert_eq!(code, 0, "{at}: {said}");
    let value = |file: &Path, more: &[&str]| {
        let mut build = (compiler.build)();
        build.arg(level).args(more);
        code_at("c++20", &root, build, file).unwrap_or_else(|| panic!("{at}: {}", file.display()))
    };
    let source = root.join("src/m.cpp");
    assert_eq!([value(&source, &[]), value(&source, &["-DWRONG"])], [7, 50], "{at}");
    if !patch(&root).is_empty() {
        return Ok(value(&published(&root), &["-DWRONG"]));
    }
    let [reader] = rows(&summary, "unconfirmed") else { panic!("{at}: {said}") };
    Err(get_str(reader, "reason").unwrap().to_owned())
}

/// Nothing that `compilers` read wrongly is published. A text changed, or with
/// g++ at `-O0`, where a call is one of another symbol, that call.
fn never_published(tag: &str, main: &str, compilers: Vec<Compiler>, levels: &[&str]) {
    for compiler in compilers {
        for level in levels {
            let why = read_wrongly(tag, main, &compiler, level);
            let why = why.expect_err(&format!("{tag} {} {level}", compiler.name));
            let call = compiler.name != "clang" && why.contains("_ZL5whichPv`");
            assert!(
                why.contains("a changed text") || call,
                "{tag} {} {level}: {why}",
                compiler.name
            );
        }
    }
}

fn all(what: &str) -> Vec<Compiler> {
    let mut all = gccs(what);
    all.push(clang());
    all
}

/// WP-915 §2: a variable that the program calls like the name of a type is none,
/// in a function, at the scope of a namespace, and as a variable template or a
/// specialization of one, whose name clang gives to the instance. Without that rule
/// the image was published with clang at both levels, and was 50. So it was with g++
/// at `-O2` but for the template and the partial specialization, whose names g++ does
/// not use.
#[test]
fn wp915_a_variable_called_like_the_name_of_a_type_is_compared() {
    let local = "static const char *which(int *) {
  static const char a[] asm(\"_ZTS1a\") = \"1a\"; return a; }
static const char *which(void *) {
  static const char b[] asm(\"_ZTS1b\") = \"1b\"; return b; }
";
    let of_namespace = "static const char a[] asm(\"_ZTS1a\") = \"1a\";
static const char b[] asm(\"_ZTS1b\") = \"1b\";
static const char *which(int *) { return a; }
static const char *which(void *) { return b; }
";
    let template = "template <class T, int N> static const char a[] asm(\"_ZTS1a\") = \"1a\";
template <class T, int N> static const char b[] asm(\"_ZTS1b\") = \"1b\";
static const char *which(int *) { return a<int, 0>; }
static const char *which(void *) { return b<int, 0>; }
";
    // The front end does not record the names of these two.
    let explicit = "namespace {
template <class T> const char a[3] = \"xx\";
template <class T> const char b[3] = \"xx\";
template <> const char a<int>[3] asm(\"_ZTS1a\") = \"1a\";
template <> const char b<int>[3] asm(\"_ZTS1b\") = \"1b\";
}
static const char *which(int *) { return a<int>; }
static const char *which(void *) { return b<int>; }
";
    let partial = "template <class T> static const char a[3] = \"xx\";
template <class T> static const char b[3] = \"xx\";
template <class T> static const char a<T *>[3] asm(\"_ZTS1a\") = \"1a\";
template <class T> static const char b<T *>[3] asm(\"_ZTS1b\") = \"1b\";
static const char *which(int *) { return a<int *>; }
static const char *which(void *) { return b<int *>; }
";
    for (tag, which) in [
        ("local", local),
        ("namespace", of_namespace),
        ("template", template),
        ("explicit", explicit),
        ("partial", partial),
    ] {
        let main = format!("{READING}{which}{READS}");
        never_published(tag, &main, all("a variable called like a type"), &["-O0", "-O2"]);
    }
}

/// `which` for `int *` and for `void *`, each with an `asm` statement that defines
/// the text it returns, called like the name of a type. `first` begins the text of
/// the statement. With `by_operand` an operand gives the end of the symbol, and no
/// text has it whole. For `AArch64` g++ takes the address of a symbol as an `S` and
/// not as an `i`, where the code does not depend on its place.
fn by_statements(first: &str, by_operand: bool) -> String {
    let symbolic = if cfg!(target_arch = "aarch64") { "S" } else { "i" };
    let which = |parameter: &str, name: &str| {
        let (symbol, operand) = if by_operand {
            ("_ZT%c1".to_owned(), format!(" : \"{symbolic}\"(&S{name})"))
        } else {
            (format!("_ZTS{name}"), String::new())
        };
        let address = address(&symbol);
        format!(
            "static inline const char *which({parameter} *) {{ const char *r;
  asm(\"{first}.pushsection .rodata\\n{symbol}:\\n\\t.string \\\"{name}\\\"\\n\\t.popsection\\n\\t{address}\"
      : \"=r\"(r){operand}); return r; }}
"
        )
    };
    let operands = "extern \"C\" { extern int S1a, S1b; int S1a, S1b; }\n";
    let operands = if by_operand { operands } else { "" };
    format!("{operands}{READING}{}{}{READS}", which("int", "1a"), which("void", "1b"))
}

/// An instruction that takes the address of `symbol`, as `asm` has it.
fn address(symbol: &str) -> String {
    if cfg!(target_arch = "aarch64") {
        format!("adrp %0, {symbol}\\n\\tadd %0, %0, :lo12:{symbol}")
    } else {
        format!("leaq {symbol}(%%rip), %0")
    }
}

/// WP-915 §2: nor is what an `asm` statement defines. Without that rule the image
/// was published with g++ at both levels, and was 50. The second program ends the
/// region of the statement itself, and only its text shows the symbol. In the third
/// only the region shows it. Clang writes the statement twice at `-O2`, once in
/// `main`, which no assembler takes.
#[test]
fn wp915_a_text_of_an_asm_statement_is_compared() {
    for (tag, first) in [("statement", ""), ("forged", "#NO_APP\\n")] {
        let main = by_statements(first, false);
        never_published(tag, &main, gccs("an asm statement"), &["-O0", "-O2"]);
        never_published(tag, &main, vec![clang()], &["-O0"]);
    }
    let main = by_statements("", true);
    never_published("operand", &main, gccs("an asm statement"), &["-O0", "-O2"]);
}

/// WP-915 §2: nor what an `asm` at the scope of the file defines. Around it clang
/// writes no mark, and it writes the second spelling as the one line that the name
/// of a type has; g++ copies either. With both texts in the file each side has both
/// symbols, and they are compared by their names; with one of them the text changes.
#[test]
fn wp915_a_text_of_an_asm_declaration_is_compared() {
    let which = |parameter: &str, name: &str| {
        format!(
            "static const char *which({parameter}) {{ const char *r; asm(\"{}\" : \"=r\"(r)); return r; }}\n",
            address(&format!("_ZTS{name}"))
        )
    };
    for (tag, directive, end) in [("string", ".string", ""), ("ascii", ".ascii", "\\\\0")] {
        let [a, b] = ["1a", "1b"].map(|name| {
            format!(
                "asm(\".pushsection .rodata\\n_ZTS{name}:\\n\\t{directive} \\\"{name}{end}\\\"\\n\\t.popsection\");\n"
            )
        });
        let functions = which("int *", "1a") + &which("void *", "1b");
        let both = format!("{READING}{a}{b}{functions}{READS}");
        let [a, b] = [("1a", a), ("1b", b)].map(|(name, text)| text + &which("P *", name));
        let one = format!("{READING}#ifdef WRONG\n{b}#else\n{a}#endif\n{READS}");
        for (declared, main, part) in
            [("both", both, "the compiler emits something else"), ("one", one, "a changed text")]
        {
            for compiler in all("an asm declaration") {
                for level in ["-O0", "-O2"] {
                    let why = read_wrongly(&format!("{declared}-{tag}"), &main, &compiler, level);
                    let why = why.expect_err(compiler.name);
                    assert!(why.contains(part), "{declared} {tag} {}: {why}", compiler.name);
                }
            }
        }
    }
}
