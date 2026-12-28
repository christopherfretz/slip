//! What stays for a reader that the comparison of the emitted code refuses for
//! a changed text is what its printed arguments name
//! (`spec/landed/migrate/WP-863.md` §6), in runs of the command with each
//! compiler.

use super::emitted_images::{Compiler, Program, Ran, clang, gccs};
use super::wp463_ladders::rows;
use super::wp584_compilers::{code_at, movers, published};
use super::wp584_operators::write_image;
use super::wp636_stays::control;
use super::*;

const JUDGED: &str = "--judged-control";
const STANDARDS: [&str; 2] = ["c++17", "c++23"];
const LEVELS: [&str; 2] = ["-O0", "-O2"];
const CHANGED: &str = "a changed text is not accepted yet";

/// Read-only. The value of `SAID` depends on the text. The compiler does not
/// know it, for `say` reads the text through `last`.
const DEP: &str = "namespace lib { struct Present { int v; }; inline int present() { return 1; } }
const char *volatile last;
#define SAID(x) say(#x, x)
__attribute__((noinline)) static int say(const char *t, int v) {
  last = t; t = last; int n = 0; while (*t) n += *t++; return n % 50 + v; }
";
/// The first program.
const SHAPE: &str = "namespace app {
inline int digit(int c) { return c - '0'; }
inline int other() { return 2; }
struct Wide { int v; };
}
int main() { return SAID(app::digit('7')) + app::other() + app::Wide{1}.v; }
";

fn compilers(what: &str) -> Vec<Compiler> {
    let mut all = gccs(what);
    all.push(clang());
    all
}

/// Runs the program from `app` to `lib` for every compiler, standard and level.
fn each(program: &Program, beside: &[(&str, &str)], check: impl Fn(&Compiler, &str, &Ran)) {
    for compiler in compilers("the texts that a macro prints") {
        for standard in STANDARDS {
            for level in LEVELS {
                let spaces = ["app", "lib"];
                let flags = &[level];
                let ran = program.run_between(spaces, &compiler, standard, JUDGED, flags, beside);
                check(&compiler, standard, &ran);
            }
        }
    }
}

/// Each unit that stayed with its reason, and how many files did, by stay.
fn stays(ran: &Ran) -> Vec<(Vec<[&str; 2]>, usize)> {
    let unit = |u| ["name", "reason"].map(|key| get_str(u, key).unwrap());
    let stays = rows(control(&ran.summary), "stays").iter();
    stays
        .map(|stay| (rows(stay, "units").iter().map(unit).collect(), rows(stay, "files").len()))
        .collect()
}

/// The `[named, held, narrow, printed]` of a row of `unconfirmed`.
fn price(row: &Value) -> [u64; 4] {
    ["named_movers", "held_movers", "narrow_steps", "printed_steps"]
        .map(|key| get_u64(row, key).unwrap())
}

/// §6: the function that a printed argument names stays. The other names of the
/// file move, and the program prints and returns what it did.
#[test]
fn wp886_a_printed_name_stays_and_the_rest_of_the_file_moves() {
    let program = Program { tag: "printed", dep: DEP, main: SHAPE };
    each(&program, &[], |compiler, standard, ran| {
        let at = &ran.at;
        assert_eq!(get_str(&ran.summary, "stop_reason"), Some("refusal_free"), "{at}");
        let [row] = rows(&ran.summary, "unconfirmed") else { panic!("{at}: {}", ran.said) };
        assert!(get_str(row, "reason").unwrap().ends_with(CHANGED), "{at}: {row:?}");
        assert_eq!(stays(ran), [(vec![["app::digit(int)", "printed_name"]], 0)], "{at}");
        assert_eq!((price(row), get_str(row, "now")), ([1, 0, 1, 1], Some("equal")), "{at}");
        let line = "+int main() { return SAID(app::digit('7')) + lib::other() + lib::Wide{1}.v; }";
        assert!(ran.patch.contains(line), "{at}: {}", ran.patch);
        let [before, after] = [ran.root.join("src/m.cpp"), published(&ran.root)]
            .map(|file| code_at(standard, &ran.root, (compiler.build)(), &file));
        assert_eq!(before, after, "{at}");
    });
}

/// STATED LIMIT, §6: here the compiler knows the text, and at `-O2` it computes
/// with the letters. The code then differs in a number and not in a text alone,
/// so the right image holds all of the file.
#[test]
fn wp886_limit_a_number_made_of_a_printed_text_holds_the_file() {
    let known = DEP.replace("t = last; ", "");
    assert_ne!(known, DEP);
    let program = Program { tag: "printed-known", dep: &known, main: SHAPE };
    each(&program, &[], |_, _, ran| {
        let at = &ran.at;
        if at.contains("-O0") {
            assert_eq!(stays(ran), [(vec![["app::digit(int)", "printed_name"]], 0)], "{at}");
            return;
        }
        ran.refused_for("the compiler emits something else: ");
        let [row] = rows(&ran.summary, "unconfirmed") else { unreachable!() };
        assert_eq!(price(row), [0, 3, 0, 0], "{at}: {row:?}");
    });
}

/// STATED LIMIT, §6: an argument counts though the compiler never emits its text,
/// and so does the function that an argument is in. Both images are right without
/// the stay of `digit` in the first and of `f` in the second.
#[test]
fn wp886_limit_an_argument_that_is_not_emitted_and_its_function_stay_too() {
    let unused = SHAPE.replace(
        "return SAID(app::digit('7')) + app::other()",
        "if (false) SAID(app::digit('7')); return SAID(app::other())",
    );
    let inside = SHAPE
        .replace("struct Wide", "inline int f() { return SAID(app::digit('7')); }\nstruct Wide")
        .replace("return SAID(app::digit('7')) + app::other()", "return app::f() + app::other()");
    for (tag, main, held) in [
        ("printed-unused", &unused, ["app::digit(int)", "app::other()"]),
        ("printed-inside", &inside, ["app::digit(int)", "app::f()"]),
    ] {
        let program = Program { tag, dep: DEP, main };
        each(&program, &[], |compiler, standard, ran| {
            let at = &ran.at;
            let held = held.map(|name| [name, "printed_name"]).to_vec();
            assert_eq!(stays(ran), [(held, 0)], "{at}");
            assert!(ran.patch.contains("lib::Wide{1}.v"), "{at}: {}", ran.patch);
            let [before, after] = [ran.root.join("src/m.cpp"), published(&ran.root)]
                .map(|file| code_at(standard, &ran.root, (compiler.build)(), &file));
            assert_eq!(before, after, "{at}");
        });
    }
}

/// §6: only the arguments in the files of a reader count for it. Each of two
/// commands prints one function of a header, and both call a third one.
#[test]
fn wp886_each_reader_holds_the_names_that_it_prints() {
    let header = "namespace app {
inline int a() { return 3; }
inline int b() { return 4; }
inline int c() { return 5; }
}
";
    let of = |name| {
        format!("#include \"app.h\"\nint main() {{ return SAID(app::{name}()) + app::c(); }}\n")
    };
    let other = format!("#include \"dep/dep.h\"\n{}", of("b"));
    let program = Program { tag: "two-print", dep: DEP, main: &of("a") };
    let beside = [("app.h", header), ("b.cpp", &*other)];
    each(&program, &beside, |compiler, standard, ran| {
        let at = &ran.at;
        assert_eq!(get_str(&ran.summary, "stop_reason"), Some("refusal_free"), "{at}");
        let held = ["app::a()", "app::b()"].map(|name| [name, "printed_name"]).to_vec();
        assert_eq!(stays(ran), [(held, 0)], "{at}");
        for row in rows(&ran.summary, "unconfirmed") {
            assert_eq!((price(row), get_str(row, "now")), ([1, 0, 1, 1], Some("equal")), "{at}");
        }
        for name in ["a", "b"] {
            let line = format!("+int main() {{ return SAID(app::{name}()) + lib::c(); }}");
            assert!(ran.patch.contains(&line), "{at}: {}", ran.patch);
        }
        let image = write_image(&ran.root, get_str(&ran.summary, "overlay").unwrap());
        for file in ["m.cpp", "b.cpp"] {
            let [before, after] = [ran.root.join("src"), image.clone()]
                .map(|dir| code_at(standard, &ran.root, (compiler.build)(), &dir.join(file)));
            assert_eq!(before, after, "{at}: {file}");
        }
    });
}

/// §6: a wrong image stays refused. In the image `struct app::S` names another
/// type, and `main` prints the text of the other overload: 50 and not 7. The
/// function that the argument names stays, which does not cure that, and then
/// all of the file stays.
#[test]
fn wp886_a_wrong_image_with_a_printed_name_is_refused() {
    let second = "namespace lib { namespace { typedef int S; } }\n";
    let main = format!(
        "namespace app {{
namespace v1 {{ struct S {{ int v; }}; }}
using namespace v1;
inline int one() {{ return 1; }}
}}
{second}inline const char *which(app::v1::S *) {{ return \"seven\"; }}
inline const char *which(void *) {{ return \"fifty\"; }}
const char *any(void *p) {{ return which(p); }}
int main() {{
  struct app::S *p = nullptr;
  last = which(p);
  int n = last[0] == 's' ? 7 : 50;
  return n + SAID(app::one()) * 0;
}}
"
    );
    let program = Program { tag: "printed-wrong", dep: DEP, main: &main };
    let right = main.replace(second, "");
    let right = Program { tag: "printed-right", dep: DEP, main: &right };
    let spaces = ["app", "lib"];
    for compiler in gccs("a wrong image with a printed name") {
        for standard in STANDARDS {
            for level in LEVELS {
                let run = |program: &Program, mode| {
                    program.run_between(spaces, &compiler, standard, mode, &[level], &[])
                };
                let values = |ran: &Ran| {
                    [ran.root.join("src/m.cpp"), published(&ran.root)]
                        .map(|file| code_at(standard, &ran.root, (compiler.build)(), &file))
                };
                // KNOWN WRONG: a run without ladders has no comparison.
                assert_eq!(values(&run(&program, "")), [Some(7), Some(50)]);
                let ran = run(&program, JUDGED);
                let at = &ran.at;
                if level == "-O0" {
                    // The call is there, and no text is what differs first.
                    ran.refused_for("_Z5whichPv");
                    continue;
                }
                ran.refused_for(CHANGED);
                let [names, whole] = &stays(&ran)[..] else { panic!("{at}: {}", ran.said) };
                assert_eq!(*names, (vec![["app::one()", "printed_name"]], 0), "{at}");
                assert_eq!(whole.1, 1, "{at}: {whole:?}");
                let [row] = rows(&ran.summary, "unconfirmed") else { unreachable!() };
                assert_eq!(price(row)[2..], [1, 1], "{at}: {row:?}");
                let ran = run(&right, JUDGED);
                assert_eq!(values(&ran), [Some(7); 2], "{}", ran.at);
                assert_eq!(stays(&ran), std::slice::from_ref(names), "{}", ran.at);
            }
        }
    }
}

const S: &str = "struct S { int v; };\ninline int use(S s) { return s.v; }\n";
const NEVER_USED: &str = "inline int never_used() { return SAID(app::S{1}.v); }\n";

/// The image has `movers` movers, `stays` and the lines `lines`, and each of `files`
/// that is a program returns what it did.
fn moves(
    (compiler, standard, ran): (&Compiler, &str, &Ran),
    held: &[(&[[&str; 2]], usize)],
    count: u64,
    lines: &[&str],
    files: &[&str],
) {
    let at = &ran.at;
    assert_eq!(get_str(&ran.summary, "stop_reason"), Some("refusal_free"), "{at}");
    let held: Vec<_> = held.iter().map(|(units, files)| (units.to_vec(), *files)).collect();
    assert_eq!(stays(ran), held, "{at}");
    assert_eq!(movers(&ran.summary), Some(count), "{at}: {}", ran.patch);
    for line in lines {
        assert!(ran.patch.contains(&format!("+{line}\n")), "{at}: {line}: {}", ran.patch);
    }
    let image = write_image(&ran.root, get_str(&ran.summary, "overlay").unwrap());
    for file in files {
        let [before, after] = [ran.root.join("src"), image.clone()]
            .map(|dir| code_at(standard, &ran.root, (compiler.build)(), &dir.join(file)));
        assert_eq!(before, after, "{at}: {file}");
    }
}

/// §6: `S` is what an argument names that no code emits. `use(app::S{3})` finds
/// `use` only through `S`, so nothing compiles in which `S` stays alone. It is
/// given back, and then the function stays that has the changed text.
#[test]
fn wp886_a_printed_name_that_breaks_a_call_is_given_back() {
    let main = format!(
        "namespace app {{
{S}__attribute__((noinline)) inline int who() {{ return say(__PRETTY_FUNCTION__, 1); }}
inline int other() {{ return use(S{{2}}); }}
}}
{NEVER_USED}int main() {{ return app::who() + app::other() + use(app::S{{3}}); }}
"
    );
    let program = Program { tag: "printed-breaks", dep: DEP, main: &main };
    each(&program, &[], |compiler, standard, ran| {
        if ran.at.contains("-O2") {
            // `main` has the text then, and it does not move: the file stays, as it
            // does without the step.
            ran.refused_for(CHANGED);
            return;
        }
        let held: [(&[_], _); 3] =
            [(&[["app::S", "printed_name"]], 0), (&[], 0), (&[["app::who()", "emitted"]], 0)];
        let lines = [
            "inline int never_used() { return SAID(lib::S{1}.v); }",
            "int main() { return app::who() + lib::other() + use(lib::S{3}); }",
        ];
        moves((compiler, standard, ran), &held, 3, &lines, &["m.cpp"]);
        let [row] = rows(&ran.summary, "unconfirmed") else { panic!("{}: {}", ran.at, ran.said) };
        // The step that was taken counts, and what it held does not.
        assert_eq!(price(row), [1, 0, 2, 1], "{}: {row:?}", ran.at);
    });
}

/// §6: the same with a text that a printed argument makes, and the class in a
/// header. The file stays, as it does without the step, and the header moves.
#[test]
fn wp886_a_header_moves_though_what_it_prints_is_given_back() {
    let header = format!("namespace app {{\n{S}}}\n{NEVER_USED}");
    let main = "#include \"h.h\"
namespace app {
inline int local() { return 1; }
inline int other() { return use(S{2}); }
}
int main() { return SAID(app::local()) + app::other() + use(app::S{3}); }
";
    let program = Program { tag: "printed-header", dep: DEP, main };
    let line = "int main() { return SAID(app::local()) + app::other() + use(lib::S{3}); }";
    each(&program, &[("h.h", &header)], |compiler, standard, ran| {
        let printed = [["app::local()", "printed_name"], ["app::S", "printed_name"]];
        let own = [["app::local()", "file"], ["app::other()", "file"]];
        let held: [(&[_], _); 4] = [(&printed, 0), (&own[1..], 1), (&[], 0), (&own, 1)];
        moves((compiler, standard, ran), &held, 2, &[line], &["m.cpp"]);
    });
}

/// §6: what one reader prints is given back too if it breaks another one, which
/// prints nothing.
#[test]
fn wp886_a_printed_name_that_breaks_another_reader_is_given_back() {
    let header = format!("namespace app {{\n{S}}}\n");
    let main = format!(
        "#include \"h.h\"
namespace app {{
__attribute__((noinline)) inline int who() {{ return say(__PRETTY_FUNCTION__, 1); }}
}}
{NEVER_USED}int main() {{ return app::who(); }}
"
    );
    let other = "#include \"dep/dep.h\"\n#include \"h.h\"\nint main() { return use(app::S{3}); }\n";
    let program = Program { tag: "printed-other", dep: DEP, main: &main };
    let beside = [("h.h", &*header), ("b.cpp", other)];
    each(&program, &beside, |compiler, standard, ran| {
        // At `-O2` the text is in `main`, which does not move.
        let who = if ran.at.contains("-O2") { ("file", 1) } else { ("emitted", 0) };
        let (who, files) = ([["app::who()", who.0]], who.1);
        let held: [(&[_], _); 4] =
            [(&[["app::S", "printed_name"]], 0), (&who, files), (&[], 0), (&who, files)];
        let line = "int main() { return use(lib::S{3}); }";
        moves((compiler, standard, ran), &held, 2, &[line], &["m.cpp", "b.cpp"]);
    });
}

/// §6: a reader that verify cannot decide is not refused for a text, though the
/// comparison finds no difference and an argument that it reads is respelled.
#[test]
fn wp886_an_open_reader_has_no_step_for_a_printed_argument() {
    let main = "namespace app {
inline int seven() { return 7; }
inline int one() { return 1; }
}
inline int g(int n) { char a[n]; a[0] = 7; return a[0]; }
int main() { if (false) SAID(app::one()); return g(3) + app::seven(); }
";
    let program = Program { tag: "printed-open", dep: DEP, main };
    each(&program, &[], |_, _, ran| {
        let [row] = rows(&ran.summary, "unconfirmed") else { panic!("{} {}", ran.at, ran.said) };
        assert_eq!(get_str(row, "verify"), Some("unverified"), "{}: {row:?}", ran.at);
        let held = ["app::seven()", "app::one()"].map(|name| [name, "unverifiable"]);
        assert_eq!((stays(ran), price(row)[3]), (vec![(held.to_vec(), 1)], 0), "{}", ran.at);
    });
}
