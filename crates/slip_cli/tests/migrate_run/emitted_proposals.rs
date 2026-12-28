//! Symbols that the front end does not name, paired by their order
//! (`spec/landed/migrate/WP-862.md`), in runs of the command with each
//! compiler. Images written by hand are in `emitted_module/judged.rs`.

use super::emitted_images::{Compiler, Program, Ran, STANDARDS, clang, gccs};
use super::wp463_ladders::rows;
use super::*;

const JUDGED: &str = "--judged-control";
const SAID: &str = "the compiler emits something else";
const O0: &[&str] = &["-O0"];

fn compilers(what: &str) -> Vec<Compiler> {
    let mut all = gccs(what);
    all.push(clang());
    all
}

/// `[pairs, refused by the rule]` of the summary.
fn by_order(ran: &Ran, rule: &str) -> [u64; 2] {
    let readers = ran.summary.get("emitted_readers").unwrap();
    let counts = readers.get("paired_by_order").unwrap();
    let refused = counts.get("refused").unwrap();
    [get_u64(counts, "pairs").unwrap(), get_u64(refused, rule).unwrap()]
}

/// §1: a static local of an inline function and its guard, a closure and what
/// it is called by, and a name with an ABI tag.
#[test]
fn wp862_a_symbol_without_a_name_is_published() {
    let forms = [
        (
            "static-local",
            "namespace legacy { inline int &count() { static int n = 3; return ++n; } }
int main() { return legacy::count() + 3; }
",
        ),
        (
            "closure",
            "namespace legacy { inline int k() { auto f = [](int x) { return x + 4; }; return f(3); } }
int main() { return legacy::k(); }
",
        ),
        (
            "abi-tag",
            "namespace legacy { inline __attribute__((abi_tag(\"v2\"))) int made() { return 7; } }
int main() { return legacy::made(); }
",
        ),
    ];
    for (tag, main) in forms {
        let program = Program { tag, dep: "", main };
        for compiler in &compilers("a symbol without a name") {
            for standard in STANDARDS {
                let ran = program.run_with(compiler, standard, JUDGED, O0);
                ran.published(compiler, standard, [7, 7]);
                // A closure is local, and the tag is in the proposal.
                let pairs = u64::from(tag == "static-local");
                assert_eq!(by_order(&ran, "undefined"), [pairs, 0], "{}", ran.at);
            }
        }
    }
}

/// §1: the text that holds the function's name changes, and is refused as ever.
#[test]
fn wp862_a_changed_text_beside_a_static_local_is_refused() {
    let main = "namespace legacy {
inline int &count() { static int n = 3; return __PRETTY_FUNCTION__[5] == 'l' ? ++n : n; }
}
int main() { return legacy::count() + 3; }
";
    let program = Program { tag: "static-local-text", dep: "", main };
    for compiler in &compilers("a text beside a static local") {
        for standard in STANDARDS {
            let ran = program.run_with(compiler, standard, JUDGED, O0);
            // g++ reads the character out of the text.
            let gcc = compiler.name != "clang";
            ran.refused_for(if gcc { "the operand 108 became 97" } else { SAID });
        }
    }
}

/// The value of the source of a run and that of its published image, of
/// `files`: those with a command, and the headers that change.
fn values(ran: &Ran, compiler: &Compiler, standard: &str, files: &[&str]) -> [Option<i32>; 2] {
    let vfs = json::parse(&fs::read(ran.root.join("vfs.json")).unwrap()).unwrap();
    let changed: Vec<_> =
        rows(&vfs, "roots").iter().flat_map(|dir| rows(dir, "contents")).collect();
    let own = |image: bool| {
        let mut build = (compiler.build)();
        let dir = ran.root.join(if image { "own-image" } else { "own-source" });
        fs::create_dir(&dir).unwrap();
        build.arg(format!("-std={standard}")).arg("-w").arg("-I").arg(ran.root.join("src"));
        for name in files {
            let new = changed.iter().find(|file| get_str(file, "name") == Some(name));
            let new = new.filter(|_| image).map(|file| get_str(file, "external-contents").unwrap());
            let copy = dir.join(name);
            fs::copy(new.map_or_else(|| ran.root.join("src").join(name), PathBuf::from), &copy)
                .unwrap();
            if copy.extension().is_some_and(|ext| ext == "cpp") {
                build.arg(copy);
            }
        }
        let out = build.arg("-o").arg(ran.root.join("prog")).output().unwrap();
        assert!(out.status.success(), "{}: {}", ran.at, String::from_utf8_lossy(&out.stderr));
        proc::program(ran.root.join("prog")).status().unwrap().code()
    };
    [false, true].map(own)
}

/// §2: `g` is only used here, so nothing says what its new name stands for. A
/// second file that defines it does. For g++ 14 the first form has a row in the
/// file that uses it, and needs no guess there.
#[test]
fn wp862_a_symbol_that_is_only_used_needs_a_reader_that_defines_it() {
    let forms = [
        ("requires", "template <class T> requires(sizeof(T) > 1) int g(const T &)"),
        ("alias", "template <class T, enable<(sizeof(T) > 1)> = 0> int g(const T &)"),
    ];
    let enable = "template <bool, class T> struct when {};
template <class T> struct when<true, T> { using type = T; };
template <bool B> using enable = typename when<B, int>::type;
";
    let class = "namespace legacy { struct E { int v; }; }\n";
    let uses = "extern int off;\nint main() { return off ? g(legacy::E{}) : 7; }\n";
    for (tag, g) in forms {
        let main = format!("{enable}{g};\n{class}{uses}");
        let other = format!(
            "{enable}{g} {{ return 7; }}\n{class}int off = 1;\ntemplate int g(const legacy::E &);\n"
        );
        let alone = Program { tag: &format!("only-used-{tag}"), dep: "", main: &main };
        let beside = Program { tag: &format!("only-used-defined-{tag}"), dep: "", main: &main };
        for compiler in &gccs("a function that is only used") {
            for standard in STANDARDS {
                let ran = alone.run_with(compiler, standard, JUDGED, O0);
                let named = (tag, compiler.name) == ("requires", "gcc-14");
                if named {
                    assert_eq!(by_order(&ran, "undefined"), [0, 0], "{}", ran.at);
                    assert!(ran.patch.contains("namespace acme"), "{}", ran.said);
                } else {
                    ran.refused_for("nothing compared defines the symbol");
                    assert_eq!(by_order(&ran, "undefined")[1], 1, "{}", ran.at);
                }
                let more = [("other.cpp", &*other)];
                let ran = beside.run_beside(compiler, standard, JUDGED, O0, &more);
                assert!(rows(&ran.summary, "unconfirmed").is_empty(), "{}", ran.said);
                assert_eq!(by_order(&ran, "undefined"), [1, 0], "{}", ran.at);
                let files = ["m.cpp", "other.cpp"];
                assert_eq!(values(&ran, compiler, standard, &files), [Some(7); 2], "{}", ran.at);
            }
        }
    }
}

/// §2: for `AArch64` Clang puts the static locals of a function into one block at
/// `-O3`, and sets each symbol to a place in it. The target is given, so any host
/// whose Clang has it runs this; only an `AArch64` one can run the program.
#[test]
fn wp862_merged_globals_of_clang_are_compared() {
    let main = "__attribute__((noinline)) int seed(int k) { asm volatile(\"\"); return k; }
namespace legacy {
static int count(int k) {
  static int n = 3;
  static int m = 10;
  static int g = seed(1);
  n += k;
  m += 2 * k;
  g += n ^ m;
  return n + m + g;
}
}
int main() { return legacy::count(1) + legacy::count(1); }
";
    let compiler = clang();
    let flags = &["--target=aarch64-linux-gnu", "-O3"];
    for standard in STANDARDS {
        let program = Program { tag: "merged-globals", dep: "", main };
        let ran = program.run_with(&compiler, standard, JUDGED, flags);
        let mut emits = std::process::Command::new(&compiler.path);
        emits.args(flags).arg(format!("-std={standard}")).args(["-S", "-o", "-"]);
        let emits = emits.arg(ran.root.join("src/m.cpp")).output().unwrap();
        if !emits.status.success() {
            println!("SKIP: Clang has no AArch64 target");
            return;
        }
        let text = String::from_utf8(emits.stdout).unwrap();
        let guard = text.lines().find(|line| line.starts_with(".set _ZGVZN6legacy")).unwrap();
        assert!(guard.contains(", .L_MergedGlobals") && guard.contains('+'), "{guard}");
        assert_eq!(get_str(&ran.summary, "stop_reason"), Some("refusal_free"), "{}", ran.said);
        assert!(ran.patch.contains("namespace acme"), "{}", ran.said);
        assert_eq!(by_order(&ran, "undefined"), [0, 0], "{}", ran.at);
        if cfg!(target_arch = "aarch64") {
            ran.published(&compiler, standard, [64, 64]);
        }
    }
}

/// §3: the type descriptor of an enumeration has no name, and shows nothing but
/// its own.
#[test]
fn wp862_a_type_descriptor_without_a_name_is_refused() {
    let main = "namespace legacy { enum class E { a }; }
int main() { try { throw legacy::E::a; } catch (legacy::E) { return 7; } }
";
    let program = Program { tag: "type-descriptor", dep: "", main };
    for compiler in &compilers("a type descriptor") {
        for standard in STANDARDS {
            let ran = program.run_with(compiler, standard, JUDGED, O0);
            ran.refused_for("a type descriptor shows nothing but its own name");
            assert_eq!(by_order(&ran, "type_descriptor")[1], 1, "{}", ran.at);
        }
    }
}

/// §1: a name that no text of g++ holds, of the front end's list for `v<int>`,
/// whose tag g++ leaves out, and proposed for what calls the closure through a
/// pointer. The symbol that g++ writes is then one without a name, and the
/// entity is counted.
#[test]
fn wp862_a_wrong_name_leaves_a_symbol_without_a_name() {
    let forms = [
        (
            "wrong-tag",
            "namespace legacy {
template <class T> __attribute__((abi_tag(\"t\"))) inline int v = 1;
template <> inline int v<int> = 7;
}
int main() { return legacy::v<int>; }
",
        ),
        (
            "wrong-closure",
            "namespace legacy {
inline int k() { int (*p)(int) = [](int x) { return x + 4; }; return p(3); }
}
int main() { return legacy::k(); }
",
        ),
    ];
    for (tag, main) in forms {
        let program = Program { tag, dep: "", main };
        for compiler in &compilers("a wrong name") {
            for standard in STANDARDS {
                let ran = program.run_with(compiler, standard, JUDGED, O0);
                ran.published(compiler, standard, [7, 7]);
                let readers = ran.summary.get("emitted_readers").unwrap();
                let counts = readers.get("paired_by_order").unwrap();
                let in_vain = get_u64(counts, "named_not_in_text").unwrap();
                let gcc = compiler.name != "clang";
                assert_eq!(by_order(&ran, "undefined"), [u64::from(gcc), 0], "{}", ran.at);
                assert_eq!(in_vain > 0, gcc, "{}: {in_vain}", ran.at);
            }
        }
    }
}

/// Three readers of `m.cpp`'s program: `other.cpp` alone defines what it calls,
/// and only g++ compiles there a line whose column the move changes.
const DEFINER: [(&str, &str); 5] = [
    (
        "t.h",
        "#pragma once
namespace legacy { struct E { int v; }; }
template <bool, class T> struct when {};
template <class T> struct when<true, T> { using type = T; };
template <bool B> using enable = typename when<B, int>::type;
template <class T, enable<(sizeof(T) > 1)> = 0> int tg(const T &);
",
    ),
    (
        "u.h",
        "#pragma once
#include <source_location>
namespace legacy { inline int k() { return 7; } }
#ifdef WITH_COL
consteval int col(std::source_location s = std::source_location::current()) { return s.column(); }
#else
constexpr int col() { return 0; }
#endif
",
    ),
    ("w.h", "#pragma once\ninline int g() { return legacy::k() * 100 + col(); }\n"),
    (
        "other.cpp",
        "#ifndef __clang__
#define WITH_COL
#endif
#include \"t.h\"
#include \"u.h\"
#include \"w.h\"
template <class T, enable<(sizeof(T) > 1)>> int tg(const T &) { return 7; }
int off = 0;
template int tg(const legacy::E &);
int b() { return g(); }
",
    ),
    (
        "third.cpp",
        "#include \"u.h\"
namespace other { namespace newage { int k(); } }
using namespace other;
#include \"w.h\"
int c() { return g(); }
",
    ),
];
/// `::newage` is longer than `legacy`, and `newage` is not.
const TO_NEWAGE: &str = "--judged-control --from legacy --to newage";
const DEFINER_MAIN: &str = "#include \"t.h\"
extern int off;
int b();
int main() { return off ? tg(legacy::E{}) : b() / 100; }
";

/// §2 and WP-584 §2: a trial changes `other.cpp`, which then shows nothing of
/// the only definition of what `m.cpp` calls. The answer of `m.cpp` rests on
/// that file, although the trial changes no file that `m.cpp` reads. The trial
/// is lost, and the run goes on.
#[test]
fn wp862_a_trial_that_breaks_the_only_definer_does_not_stop_the_run() {
    // The static local is a pair by order of its own.
    let bodies =
        [("only-definer", "return 1;", 1), ("counted", "static int n = 0; return ++n;", 2)];
    for (tag, body, pairs) in bodies {
        let solo = format!(
            "namespace legacy {{ inline int solo() {{ {body} }} }}\nint d() {{ return legacy::solo(); }}\n"
        );
        let beside = [&DEFINER[..], &[("d.cpp", &solo)]].concat();
        let program = Program { tag, dep: "", main: DEFINER_MAIN };
        for compiler in &gccs("a trial that breaks the only definer") {
            for standard in STANDARDS {
                let ran = program.run_beside(compiler, standard, TO_NEWAGE, O0, &beside);
                let stop = get_str(&ran.summary, "stop_reason");
                assert_eq!(stop, Some("refusal_free"), "{}", ran.said);
                assert!(ran.patch.contains("+namespace newage { inline int solo()"), "{}", ran.at);
                assert_eq!(by_order(&ran, "undefined"), [pairs, 1], "{}", ran.at);
                let files = ["m.cpp", "other.cpp", "third.cpp", "d.cpp", "t.h"];
                assert_eq!(values(&ran, compiler, standard, &files), [Some(7); 2], "{}", ran.at);
            }
        }
    }
}

/// The other way round: a trial has a second file accepted by verify, and so
/// compared, which has the new symbol in its source. `b.cpp` is refused for
/// that, although no file that it reads changes. The run goes on and publishes
/// what has nothing to do with it. The unit of `b.cpp` stays, also in an image
/// that does not reach `m.cpp` any more.
#[test]
fn wp862_a_trial_that_shows_the_symbol_elsewhere_does_not_stop_the_run() {
    let main = "int taken __asm__(\"_ZZN4acme1cEvE1n\") = 1;
namespace legacy { inline int k() { return 7; } }
namespace other { namespace acme { int k(); } }
using namespace other;
int main() { return legacy::k(); }
";
    let local = "namespace legacy { inline int c() { static int n = 6; return ++n; } }
int b() { return legacy::c(); }
";
    let apart = "namespace legacy { inline int solo() { return 1; } }
int d() { return legacy::solo(); }
";
    let program = Program { tag: "shown-elsewhere", dep: "", main };
    let beside = [("b.cpp", local), ("d.cpp", apart)];
    for compiler in &compilers("a trial that shows the symbol elsewhere") {
        for standard in STANDARDS {
            let ran = program.run_beside(compiler, standard, JUDGED, O0, &beside);
            assert_eq!(get_str(&ran.summary, "stop_reason"), Some("refusal_free"), "{}", ran.said);
            assert!(by_order(&ran, "elsewhere")[1] > 0, "{}", ran.said);
            let changed: Vec<_> = ran.patch.lines().filter(|l| l.starts_with("+++ ")).collect();
            assert_eq!(changed, ["+++ d.cpp"], "{}", ran.at);
            let files = ["m.cpp", "b.cpp", "d.cpp"];
            assert_eq!(values(&ran, compiler, standard, &files), [Some(7); 2], "{}", ran.at);
        }
    }
}

/// The commands compiled only for the pairs, and the readers without a text.
fn compiled_for_pairs(ran: &Ran) -> (u64, usize) {
    let readers = ran.summary.get("emitted_readers").unwrap();
    let rest = readers.get("compiled_for_pairs").unwrap();
    assert!(rest.get("compiler_cpu_seconds").is_some(), "{}", ran.said);
    (get_u64(rest, "commands").unwrap(), rows(rest, "without_text").len())
}

/// Two templates with one body. `m.cpp` calls the first in the source and the
/// second in the image.
const ALIKE: &str = "#pragma once
template <class T> __attribute__((noipa)) int f(T) { static int n = 0; return ++n; }
template <class T> __attribute__((noipa)) int f(int) { static int n = 0; return ++n; }
namespace acme { namespace { typedef int S; } }
";
const CALLS_ONE: &str =
    "namespace legacy { namespace v1 { struct S { int v; }; } using namespace v1; }
char kind(legacy::v1::S *);
long kind(void *);
int main() {
  struct legacy::S *p = nullptr;
  if constexpr (sizeof(kind(p)) == 1) return f(1);
  else return f<int>(1);
}
";

/// §2, rule 2: `b.cpp` calls the first template too, and no edit reaches it. In
/// the source the two files count in one static local, so the program returns 2,
/// and in the image each in its own. `m.cpp` alone is equal under its pairs.
/// The same with an edit that reaches both files, and the mirror: there `b.cpp`
/// calls the second template, and the image would return 2 and not 1.
#[test]
fn wp862_an_unreached_command_that_keeps_the_symbol_holds_the_pair() {
    let y = ("y.h", "#pragma once\nnamespace legacy { struct Y {}; }\n");
    let reached = format!("#include \"y.h\"\n{CALLS_ONE}");
    let cases = [
        ("unreached", CALLS_ONE, "int seed = f(1);\n", &[][..], 2),
        ("reached", &reached, "#include \"y.h\"\nint seed = f(1);\n", &[y], 2),
        ("mirror", CALLS_ONE, "int seed = f<int>(1);\n", &[], 1),
    ];
    for (tag, main, beside, more, value) in cases {
        let program = Program { tag: &format!("alike-{tag}"), dep: ALIKE, main };
        let b = format!("#include \"dep/dep.h\"\n{beside}");
        let files = [&[("b.cpp", &*b)], more].concat();
        for compiler in &compilers("a command that no edit reaches") {
            for standard in STANDARDS {
                let ran = program.run_beside(compiler, standard, JUDGED, O0, &files);
                let at = format!("{}: {}", ran.at, ran.said);
                let changed: Vec<_> = ran.patch.lines().filter(|l| l.starts_with("+++ ")).collect();
                let header = if more.is_empty() { &[][..] } else { &["+++ y.h"] };
                assert_eq!(changed, header, "{at}");
                // clang++ calls the two templates in another order of the
                // text, and finds a difference in `m.cpp` itself.
                let gcc = compiler.name != "clang";
                assert_eq!(by_order(&ran, "elsewhere")[1], u64::from(gcc), "{at}");
                let compiled = u64::from(gcc && more.is_empty());
                assert_eq!(compiled_for_pairs(&ran), (compiled, 0), "{at}");
                let names =
                    ["m.cpp", "b.cpp"].into_iter().chain(more.iter().map(|(name, _)| *name));
                let names: Vec<&str> = names.collect();
                assert_eq!(values(&ran, compiler, standard, &names), [Some(value); 2], "{at}");
            }
        }
    }
}

/// §2, rule 2: without a pair by order no command is compiled for one.
#[test]
fn wp862_an_image_without_a_pair_by_order_compiles_no_other_command() {
    let main = "namespace legacy { inline int k() { return 7; } }
int main() { return legacy::k(); }
";
    let program = Program { tag: "no-pair", dep: "", main };
    let beside = [("b.cpp", "int b() { static int n = 0; return ++n; }\n")];
    for compiler in &compilers("an image without a pair by order") {
        for standard in STANDARDS {
            let ran = program.run_beside(compiler, standard, JUDGED, O0, &beside);
            assert!(ran.patch.contains("namespace acme"), "{}", ran.said);
            assert_eq!(by_order(&ran, "elsewhere"), [0, 0], "{}", ran.at);
            assert_eq!(compiled_for_pairs(&ran), (0, 0), "{}", ran.said);
        }
    }
}
