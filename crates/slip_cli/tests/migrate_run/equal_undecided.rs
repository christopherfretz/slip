//! A reader that verify refuses for equal undecided rows alone, and the
//! compiler that decides it (`spec/landed/migrate/WP-794.md`).

use std::collections::BTreeSet;

use super::emitted_images::{Compiler, Ran, clang, compiled_by, failing, gccs};
use super::emitted_proposals::by_order;
use super::refused::TEXTS;
use super::wp438_judge::{run_text, run_to_end};
use super::wp463_ladders::rows;
use super::wp584_compilers::movers;
use super::wp630_flipped_value::{findings_of, image_report};
use super::*;

pub(super) const ENGINE: &str = "--judged-control";
pub(super) const LADDERS: &str = "--site-ladders";
/// No option: the records alone decide, as before WP-713.
const ORDINARY: &str = "";
pub(super) const OTHER: &str = "the compiler emits something else";
/// Why no comparison decides a reader without `--closed-world`.
pub(super) const NOT_CLOSED: &str = "the plan is not of a closed world, and another build may use what \
                                     no command here emits";

/// Files under `src`; `m.cpp` is the program, and `dep` is read-only.
pub(super) struct Case {
    tag: String,
    policy: &'static str,
    files: Vec<(&'static str, String)>,
}

impl Case {
    pub(super) fn new(tag: &str, files: &[(&'static str, &str)]) -> Self {
        let files = files.iter().map(|&(path, text)| (path, text.to_owned())).collect();
        Self { tag: tag.to_owned(), policy: "", files }
    }

    /// The same with the lines of a policy file.
    pub(super) fn with_policy(
        tag: &str,
        policy: &'static str,
        files: &[(&'static str, &str)],
    ) -> Self {
        Self { policy, ..Self::new(tag, files) }
    }

    pub(super) fn file(&self, name: &str) -> &str {
        &self.files.iter().find(|(path, _)| *path == name).unwrap().1
    }

    pub(super) fn run(&self, compiler: &Compiler, standard: &str, options: &[&str]) -> Ran {
        self.run_with(compiler, standard, options, "\"-c\"")
    }

    /// `level` stands in every command for its `-c`. `MAIN` in an option is the
    /// path of `m.cpp`, `LOW` that of `low.S` beside it, `ROOT` the directory of the run.
    fn run_with(&self, compiler: &Compiler, standard: &str, options: &[&str], level: &str) -> Ran {
        let (code, _, ran) = self.run_beside(compiler, standard, options, level, &[]);
        assert_eq!(code, 0, "{}", ran.at);
        ran
    }

    /// The database has the commands `more` too: the words, the last of which
    /// is the file. The result has the exit code and the output.
    pub(super) fn run_beside(
        &self,
        compiler: &Compiler,
        standard: &str,
        options: &[&str],
        level: &str,
        more: &[&[&str]],
    ) -> (i32, String, Ran) {
        let words = [&[self.tag.as_str(), compiler.name, standard, level], options].concat();
        let at: String = words.join("-");
        let at: String = at.chars().filter(|c| c.is_alphanumeric() || "+-_".contains(*c)).collect();
        // The options can hold paths, and a file name has an end.
        let at = format!("wp794-{}", &at[..at.len().min(120)]);
        let root = test_root(&at);
        let extra = self.files.iter().filter(|(path, _)| *path != "m.cpp");
        let extra: Vec<_> = extra.map(|(path, text)| (*path, text.as_str())).collect();
        let main = root.join("src/m.cpp");
        let options = options.iter().map(|o| {
            let low = main.with_file_name("low.S");
            o.replace("MAIN", main.to_str().unwrap())
                .replace("LOW", low.to_str().unwrap())
                .replace("ROOT", root.to_str().unwrap())
        });
        let options: Vec<_> = options.collect();
        let options: Vec<_> = options.iter().map(String::as_str).collect();
        let options = (&options[..], standard);
        let main = self.file("m.cpp");
        let (code, output, summary) =
            run_to_end(&root, "40", main, self.policy, &extra, options, |db| {
                compiled_by(db, compiler.path.to_str().unwrap());
                let raw = fs::read_to_string(db).unwrap().replace("\"-c\"", level);
                let mut raw = raw.trim_end().strip_suffix(']').unwrap().to_owned();
                for words in more {
                    let (src, file) = (root.join("src"), words.last().unwrap());
                    let command = format!(
                        ",{{\"directory\":\"{}\",\"file\":\"{file}\",\"arguments\":[\"{}\"]}}",
                        src.display(),
                        words.join("\",\"")
                    );
                    raw += &command;
                }
                fs::write(db, raw + "]\n").unwrap();
            });
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        let said = fs::read_to_string(root.join("summary.json")).unwrap();
        (code, output, Ran { at, root, summary, patch, said })
    }
}

/// What the program of a directory returns.
pub(super) fn value(compiler: &Compiler, standard: &str, tree: &Path, level: &str) -> i32 {
    let units = fs::read_dir(tree).unwrap().map(|file| file.unwrap().path());
    let units = units.filter(|file| file.extension().is_some_and(|ext| ext == "cpp"));
    let mut build = (compiler.build)();
    build.arg(format!("-std={standard}")).args([level, "-w", "-I"]).arg(tree).args(units);
    let program = tree.join("prog");
    let out = build.arg("-o").arg(&program).output().unwrap();
    assert!(out.status.success(), "{}: {}", tree.display(), String::from_utf8_lossy(&out.stderr));
    proc::program(&program).status().unwrap().code().unwrap()
}

/// The image is published, and the program returns `values` before and after.
/// The result has the directory of each.
pub(super) fn moved(
    ran: &Ran,
    compiler: &Compiler,
    standard: &str,
    values: [i32; 2],
) -> [PathBuf; 2] {
    assert_eq!(get_str(&ran.summary, "stop_reason"), Some("refusal_free"), "{}", ran.at);
    let opened = ["namespace acme", "namespace msys"].iter().any(|new| ran.patch.contains(new));
    assert!(opened, "{}: {}", ran.at, ran.patch);
    let trees = ["src", "image"].map(|dir| ran.root.join(dir));
    copy(&trees[0], &trees[1]);
    let mut patch = proc::tool("patch");
    patch.args(["-s", "-p0", "-d"]).arg(&trees[1]).arg("-i").arg(ran.root.join("final.patch"));
    assert!(patch.status().unwrap().success(), "{}", ran.at);
    for (tree, want) in trees.iter().zip(values) {
        assert_eq!(value(compiler, standard, tree, "-O0"), want, "{}: {}", ran.at, tree.display());
    }
    trees
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for file in fs::read_dir(from).unwrap().map(|file| file.unwrap()) {
        let to = to.join(file.file_name());
        if file.file_type().unwrap().is_dir() {
            copy(&file.path(), &to);
        } else {
            fs::copy(file.path(), to).unwrap();
        }
    }
}

/// `m.cpp` was marked and the comparison accepted it.
fn decided(ran: &Ran) {
    decided_in(ran, "/m.cpp");
}

/// [`decided`] of the reader `file`.
pub(super) fn decided_in(ran: &Ran, file: &str) {
    let rows: Vec<_> = rows(&ran.summary, "emitted")
        .iter()
        .filter(|row| get_str(row, "main").unwrap().ends_with(file))
        .collect();
    let [row] = rows[..] else { panic!("{}: {}", ran.at, ran.said) };
    let undecided = get_field(row, "undecided").unwrap();
    assert_eq!(get_field(undecided, "accepted"), Some(&Value::Bool(true)), "{}: {row:?}", ran.at);
    assert!(get_u64(undecided, "rows").unwrap() > 0, "{}: {row:?}", ran.at);
    assert!(get_u64(row, "moved_entities").unwrap() > 0, "{}: {row:?}", ran.at);
}

/// Nothing is published, and the report says why the comparison does not
/// decide `m.cpp`, and that no option does.
pub(super) fn left_open(ran: &Ran, why: &str) {
    left_out(ran, why);
    let [reader] = rows(&ran.summary, "unconfirmed") else { unreachable!() };
    assert_eq!(get_field(reader, "release"), Some(&Value::Null), "{}", ran.at);
    assert_eq!(get_str(reader, "verify"), Some("unverified"), "{}", ran.at);
}

/// GCC takes the explicit constructor of `X` for a second candidate if the
/// new namespace has a `k` too: then the default argument of `can` fails and
/// the other `can` is called. Clang calls the same one in both cases. Verify
/// cannot decide a row of a local class of a lambda, and has five of them.
pub(super) fn dep(name: &str) -> String {
    format!(
        "#pragma once
struct X {{ explicit constexpr X() {{}} }};
struct Y {{ }};
struct B {{ }};
constexpr int k(Y, const B &) {{ return 7; }}
namespace legacy {{ }}
namespace acme {{ constexpr int {name}(X, const B &) {{ return 9; }} }}
"
    )
}

pub(super) const CAN: &str = "#include \"dep/dep.h\"
namespace legacy { struct E : B { int v; }; MOVED }
template <class T> T &&dv();
template <class F, class A, class L, class = decltype(dv<F>()(dv<A>()))>
constexpr int can(L, int) { return FIRST; }
template <class F, class A, class L> constexpr int can(L, long) { return SECOND; }
constexpr auto t = [](auto x) -> decltype(k({}, x), char()) { return 0; };
";
pub(super) const ASK: &str =
    "([] { struct L { }; return can<decltype(t), legacy::E, L>(L{}, 0); }())";

pub(super) fn asking(
    tag: &str,
    name: &str,
    moved: &str,
    (first, second): (&str, &str),
    rest: &str,
) -> Case {
    let can = CAN.replace("MOVED", moved).replace("FIRST", first).replace("SECOND", second);
    let main = format!("{can}{}", rest.replace("ASK", ASK));
    Case::new(&format!("{tag}-{name}"), &[("dep/dep.h", &dep(name)), ("m.cpp", &main)])
}

const G: &str = "int g() { return 0; }";
pub(super) const VALUES: (&str, &str) = ("7", "50");

/// The array bound asks, and a moved function is called.
fn array(name: &str) -> Case {
    let rest = "int main() { char a[ASK]; return sizeof a + legacy::g(); }\n";
    asking("array", name, G, VALUES, rest)
}

pub(super) fn compilers() -> Vec<Compiler> {
    let mut all = gccs("rows that verify cannot decide");
    all.push(clang());
    all
}

/// §1: what verify cannot decide, the compiler of the command does. The right
/// image is published; the wrong one of the same rows is refused.
#[test]
fn wp794_equal_undecided_rows_are_decided_by_the_compiler() {
    let _back_out = back_out::back_out();
    for standard in ["c++20", "c++23"] {
        for compiler in compilers() {
            for mode in [ENGINE, LADDERS] {
                let options = [mode, "--closed-world"];
                let right = array("other").run(&compiler, standard, &options);
                moved(&right, &compiler, standard, [7, 7]);
                decided(&right);
                let wrong = array("k").run(&compiler, standard, &options);
                if compiler.name == "clang" {
                    // The database's compiler decides; a product built by another
                    // compiler than the database names is outside the closed
                    // world (`WP-713.md` §1).
                    moved(&wrong, &compiler, standard, [7, 7]);
                } else {
                    left_open(&wrong, OTHER);
                }
            }
        }
    }
}

/// §2: only a comparison that was made in the closed world decides, and no
/// option stands for it.
#[test]
fn wp794_without_the_comparison_the_reader_stays_refused() {
    let _back_out = back_out::back_out();
    let own = clang();
    let root = test_root("wp794-options");
    let absent = Compiler { path: "/nowhere/bin/clang++-19".into(), ..clang() };
    let fails = format!("{}={}", absent.path.display(), failing(&root).display());
    let released = "--publish-unconfirmed=MAIN";
    let missing = format!("--allow-not-compiled={}", absent.path.display());
    let runs: [(&Compiler, &[&str], &str); 4] = [
        (&own, &[], "not of a closed world"),
        (&own, &[released], "not of a closed world"),
        (&absent, &["--closed-world", &missing], "is not on this machine"),
        (&absent, &["--closed-world", "--compiler", &fails], "out of luck"),
    ];
    for (compiler, options, why) in runs {
        for mode in [ENGINE, LADDERS] {
            let options = [&[mode], options].concat();
            left_open(&array("other").run(compiler, "c++23", &options), why);
        }
    }
}

const RELEASED: &str = "--publish-unconfirmed=MAIN";

/// §5: a symbol that changed and that the front end does not name is paired by
/// its order, and the rules of WP-862 confirm the pair here. So the comparison
/// decides the reader: the right image is published, and the wrong one of the
/// same rows is refused.
#[test]
fn wp862_a_symbol_without_a_name_decides_an_undecided_reader() {
    let _back_out = back_out::back_out();
    // A guard; the twin's value is a constant.
    let variable = |made: &str| {
        let moved = format!("{G} inline {made} made() {{ return 0; }} inline int more = made();");
        let rest = "int main() { char a[ASK]; return sizeof a + legacy::g() + legacy::more; }\n";
        (moved, rest)
    };
    // A thunk; the twin has one base.
    let class = |bases: &str| {
        let moved = format!(
            "{G} struct A {{ virtual int a() {{ return 1; }} int x = 0; }};
struct B {{ virtual int b() {{ return 2; }} int y = 0; }};
struct S : {bases} {{ int b() override {{ return 0; }} }};"
        );
        let rest = "int main() { char a[ASK]; legacy::S s; legacy::B *b = &s; \
                    return sizeof a + legacy::g() + b->b(); }\n";
        (moved, rest)
    };
    let shapes = [
        ("guard", variable("int"), 1),
        ("guard-twin", variable("constexpr int"), 0),
        ("thunk", class("A, B"), 1),
        ("thunk-twin", class("B"), 0),
    ];
    for (tag, (moves, rest), pairs) in &shapes {
        for name in ["other", "k"] {
            let case = asking(tag, name, moves, VALUES, rest);
            for standard in ["c++20", "c++23"] {
                for compiler in compilers() {
                    for mode in [ENGINE, LADDERS] {
                        let ran = case.run(&compiler, standard, &[mode, "--closed-world"]);
                        if name == "k" && compiler.name != "clang" {
                            left_open(&ran, OTHER);
                            continue;
                        }
                        moved(&ran, &compiler, standard, [7, 7]);
                        decided(&ran);
                        assert_eq!(by_order(&ran, "elsewhere"), [*pairs, 0], "{}", ran.at);
                    }
                }
            }
        }
    }
}

/// §5: a pair by order that the rules of WP-862 do not confirm decides no
/// undecided reader, and no option releases it. Here `other.cpp` has the new
/// name of the guard for a variable of its own, which is not 0. In the image the
/// two are one: `more` is never written, and the program returns 7 and not 8.
/// With the judged control `more` stays, and the image after that is right.
#[test]
fn wp862_a_refused_pair_by_order_decides_no_undecided_reader() {
    let _back_out = back_out::back_out();
    let moves = format!("{G} inline int made() {{ return 1; }} inline int more = made();");
    let rest = "int other();
int main() { char a[ASK]; return sizeof a + legacy::g() + legacy::more + other(); }\n";
    let mut case = asking("guard-elsewhere", "other", &moves, VALUES, rest);
    let other = "namespace legacy { inline int none() { return 0; } }
extern long long taken __asm__(\"_ZGVN4acme4moreE\");
long long taken = 1;
int other() { return legacy::none(); }\n";
    case.files.push(("other.cpp", other.to_owned()));
    let why = "another command keeps it or has its new name in the source";
    for standard in ["c++20", "c++23"] {
        for compiler in compilers() {
            for options in
                [&[LADDERS, "--closed-world"][..], &[LADDERS, "--closed-world", RELEASED]]
            {
                let ran = case.run(&compiler, standard, options);
                left_open(&ran, why);
                assert_eq!(by_order(&ran, "elsewhere")[1], 1, "{}", ran.at);
            }
            let ran = case.run(&compiler, standard, &[ENGINE, "--closed-world"]);
            moved(&ran, &compiler, standard, [8, 8]);
            let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}", ran.said) };
            assert!(get_str(reader, "reason").unwrap().ends_with(why), "{}: {reader:?}", ran.at);
        }
    }
}

/// §6: a command that nothing compares says nothing of a reader, which is
/// judged by its own code. An assembler file reads the changed header, and two
/// commands do not say what they read. Without an option for each of them
/// nothing is published. With them the comparison decides the reader, and the
/// report names and counts what it did not compare.
#[test]
fn wp794_a_released_command_leaves_the_comparison_its_say() {
    let can = CAN.replace("MOVED", G).replace("FIRST", "7").replace("SECOND", "50");
    let files = |name: &str| {
        [
            ("dep/dep.h", dep(name)),
            ("l.h", format!("#pragma once\n#ifndef __ASSEMBLER__\n{can}#endif\n")),
            ("low.S", "#include \"l.h\"\n".to_owned()),
            ("one.asm", "; one\n".to_owned()),
            ("two.asm", "; two\n".to_owned()),
            (
                "m.cpp",
                format!(
                    "#include \"l.h\"\nint main() {{ char a[{ASK}]; return sizeof a + legacy::g(); }}\n"
                ),
            ),
        ]
    };
    let ask = "--allow-not-asked=ld";
    for standard in ["c++20", "c++23"] {
        for compiler in compilers() {
            let path = compiler.path.to_str().unwrap();
            let words = ["ld", "-f", "elf64"];
            let more: [&[&str]; 3] = [
                &[path, "-c", "low.S"],
                &[&words[..], &["one.asm"]].concat(),
                &[&words[..], &["two.asm"]].concat(),
            ];
            for (name, mode) in
                [("other", ENGINE), ("other", LADDERS), ("k", ENGINE), ("k", LADDERS)]
            {
                let files = files(name);
                let files: Vec<_> =
                    files.iter().map(|(path, text)| (*path, text.as_str())).collect();
                let case = Case::new(&format!("beside-{name}"), &files);
                let run = |options: &[&str]| {
                    let options = [&[mode, "--closed-world"], options].concat();
                    case.run_beside(&compiler, standard, &options, "\"-c\"", &more)
                };
                let low = "--publish-unconfirmed=LOW";
                for (options, held) in
                    [(&[][..], ["low.S", "ld"]), (&[low], ["", "ld"]), (&[ask], ["low.S", ""])]
                {
                    let (_, said, ran) = run(options);
                    assert_eq!(ran.patch, "", "{}: {said}", ran.at);
                    if name == "other" {
                        for held in held.iter().filter(|held| !held.is_empty()) {
                            let named =
                                |l: &str| l.starts_with("not confirmed") && l.contains(held);
                            assert!(said.lines().any(named), "{}: {said}", ran.at);
                        }
                    }
                }
                let (code, said, ran) = run(&[low, ask]);
                if name == "k" && compiler.name != "clang" {
                    left_open(&ran, OTHER);
                    continue;
                }
                assert_eq!(code, 5, "{}: {said}", ran.at);
                moved(&ran, &compiler, standard, [7, 7]);
                decided(&ran);
                let what = "not compared, released by option";
                let low = ran.root.join("src/low.S").display().to_string();
                let line = format!(
                    "{what}: 3 command(s) that the front end does not take, 2 by {ask}, 1 by \
                     --publish-unconfirmed={low}\n"
                );
                assert!(said.contains(&line), "{}: {said}", ran.at);
                let outside = get_field(&ran.summary, "not_taken_by_the_front_end").unwrap();
                assert_eq!(get_u64(outside, "not_compared"), Some(3), "{outside:?}");
                let listed = rows(&ran.summary, "emitted").iter();
                let listed: BTreeSet<_> = listed
                    .filter(|row| get_str(row, "result") == Some(what))
                    .map(|row| {
                        let main = get_str(row, "main").unwrap().rsplit('/').next().unwrap();
                        let option = get_str(row, "option").unwrap().split('=').next().unwrap();
                        (main, option)
                    })
                    .collect();
                let want = [
                    ("low.S", "--publish-unconfirmed"),
                    ("one.asm", "--allow-not-asked"),
                    ("two.asm", "--allow-not-asked"),
                ];
                assert_eq!(listed, want.into(), "{}: {}", ran.at, ran.said);
            }
        }
    }
}

/// §6: a run of a part of the database publishes nothing, and names and counts
/// what it left out. The whole of it is decided by the comparison.
#[test]
fn wp794_a_part_of_the_database_publishes_nothing() {
    let array = array("other");
    let files = [
        ("dep/dep.h", array.file("dep/dep.h")),
        ("m.cpp", array.file("m.cpp")),
        // Not an owned file: the run refuses one that no selected command reads.
        ("../left.cpp", "int left() { return 0; }\n"),
    ];
    let case = Case::new("part", &files);
    for compiler in compilers() {
        for mode in [ENGINE, LADDERS] {
            for (options, left) in [(&["--only=/m.cpp"][..], 1), (&[], 0)] {
                let options = [&[mode, "--closed-world"], options].concat();
                let (_, said, ran) = case.run_beside(&compiler, "c++23", &options, "\"-c\"", &[]);
                let line = "not compared: 1 reader(s) that --only or --limit leaves out\n";
                assert_eq!(said.contains(line), left == 1, "{}: {said}", ran.at);
                assert_eq!(rows(&ran.summary, "not_selected").len(), left, "{}", ran.at);
                if left == 1 {
                    assert_eq!(ran.patch, "", "{}: {said}", ran.at);
                } else {
                    moved(&ran, &compiler, "c++23", [7, 7]);
                    decided(&ran);
                }
            }
        }
    }
}

/// The counts of the readers in the summary.
fn counted(ran: &Ran, names: [&str; 4]) -> [Option<u64>; 4] {
    let counts = get_field(&ran.summary, "emitted_readers").unwrap();
    names.map(|name| get_u64(counts, name))
}

/// Whose word an accepted reader is accepted on.
const WHOSE: [&str; 4] =
    ["undecided", "decided_by_records", "accepted_undecided", "decided_by_compiler"];

/// §8: with `--records-only` no compiler is looked up or started, and none is
/// needed: the one of the database does not exist.
#[test]
fn wp794_records_only_needs_no_compiler() {
    let absent = Compiler { path: "/nowhere/bin/clang++-19".into(), ..clang() };
    let main = "namespace legacy { int g() { return 5; } }\nint main() { return legacy::g(); }\n";
    let case = Case::new("records-plain", &[("dep/dep.h", ""), ("m.cpp", main)]);
    for mode in [ENGINE, LADDERS] {
        let options = [mode, "--closed-world", "--records-only"];
        let ran = case.run(&absent, "c++23", &options);
        moved(&ran, &absent, "c++23", [5, 5]);
        assert_eq!(get_field(&ran.summary, "records_only"), Some(&Value::Bool(true)));
        assert_eq!(counted(&ran, WHOSE), [Some(0), Some(1), Some(0), Some(0)], "{}", ran.at);
        assert_eq!(rows(&ran.summary, "unconfirmed").len(), 0, "{}", ran.said);
        // The same image as with the comparison.
        let compared = case.run(&clang(), "c++23", &options[..2]);
        assert_eq!(compared.patch, ran.patch, "{}", ran.at);
        assert_eq!(get_field(&compared.summary, "records_only"), Some(&Value::Bool(false)));
        assert_eq!(counted(&compared, WHOSE), [Some(0), Some(1), Some(0), Some(0)]);
    }
}

/// §8: a reader that verify cannot decide stays refused with
/// `--records-only`, the right image as well as the wrong one.
#[test]
fn wp794_records_only_leaves_undecided_rows_refused() {
    let _back_out = back_out::back_out();
    for name in ["other", "k"] {
        for mode in [ENGINE, LADDERS] {
            let case = array(name);
            let ran = case.run(&clang(), "c++23", &[mode, "--closed-world", "--records-only"]);
            assert_eq!(ran.patch, "", "{}: {}", ran.at, ran.said);
            // The engine goes on: `g` stays, and the image after that changes no file.
            let open = u64::from(mode == LADDERS);
            let counts = [Some(open), Some(1 - open), Some(0), Some(0)];
            assert_eq!(counted(&ran, WHOSE), counts, "{}", ran.at);
        }
    }
    let ran = array("other").run(&clang(), "c++23", &[ENGINE, "--closed-world"]);
    assert_eq!(counted(&ran, WHOSE), [Some(1), Some(0), Some(1), Some(1)], "{}", ran.at);
}

/// §8: what verify accepts gets no second opinion with `--records-only`: GCC
/// emits another constant here, and the records do not show it.
#[test]
fn wp794_records_only_gives_no_second_opinion() {
    let _back_out = back_out::back_out();
    let rest = "constexpr int never = ASK;\nint main() { return 7 + legacy::g(); }\n";
    let case = asking("opinion", "k", G, VALUES, rest);
    for compiler in gccs("a constant that differs") {
        let options = [ENGINE, "--closed-world", "--records-only"];
        left_out(&case.run(&compiler, "c++23", &options[..2]), OTHER);
        moved(&case.run(&compiler, "c++23", &options), &compiler, "c++23", [7, 7]);
    }
}

/// §8: each reader is counted once, by what accepted it. Verify accepts `b.cpp`
/// by its own rule although a row stayed undecided. Nothing that moved is emitted
/// for `n.cpp`, which equal code accepts too (WP-907), unless a string constant
/// of it says the name that moved.
#[test]
fn wp907_the_counts_of_a_run_add_up_to_its_readers() {
    let _back_out = back_out::back_out();
    let can = CAN.replace("FIRST", "7").replace("SECOND", "50");
    let dep = format!(
        "{}template <class T> struct K {{ char c[1]; }};
template <class T> struct Id {{ using type = T; }};
template <class T> concept C = requires (T t) {{ alignof(typename Id<int(T)>::type); hit(t); }};
namespace acme {{ int hit(const K<int> &); }}
",
        dep("other")
    );
    let main = |calls: &str| {
        let can = can.replace("MOVED", G);
        format!("{can}int main() {{ char s[{ASK}]; return sizeof s + legacy::g() + {calls}; }}\n")
    };
    let a = "namespace legacy { int own() { return 0; } }\nint a() { return legacy::own(); }\n";
    let b = "#include \"dep/dep.h\"
namespace legacy { struct V { int v = 0; }; }
bool q = C<legacy::V>;
int b() { return legacy::V().v; }
";
    // A class of its own, so that what stays for `n.cpp` is not in `m.cpp`.
    let n = format!("{can}int n() {{ char s[{ASK}]; return sizeof s - 7; }}\n");
    let n =
        n.replace("MOVED", "").replace("struct E", "struct N").replace("legacy::E", "legacy::N");
    let three = format!("int a();\nint b();\n{}", main("a() + b()"));
    let four = format!("int a();\nint b();\nint n();\n{}", main("a() + b() + n()"));
    let files = [("dep/dep.h", &*dep), ("a.cpp", a), ("b.cpp", b)];
    let right = Case::new("sum", &[&files[..], &[("m.cpp", &three)]].concat());
    let with =
        |tag, n: &str| Case::new(tag, &[&files[..], &[("n.cpp", n), ("m.cpp", &four)]].concat());
    let unnamed = with("sum-unnamed", &n);
    let told = "namespace legacy { const char *told() { return __PRETTY_FUNCTION__; } }\n";
    let refused = with("sum-refused", &format!("{n}{told}"));
    // `undecided` and `WHOSE` without it, then `refused`, then `readers`.
    let sum = |ran: &Ran| {
        let [undecided, records, accepted, by_compiler] = counted(ran, WHOSE).map(Option::unwrap);
        let [refused, readers] = ["refused", "readers"].map(|name| {
            get_u64(get_field(&ran.summary, "emitted_readers").unwrap(), name).unwrap()
        });
        assert_eq!(records + accepted + refused, readers, "{}: {}", ran.at, ran.said);
        let line = format!(
            "{readers} reader(s): {} decided by the records, {} of them although a row stayed \
             undecided; {by_compiler} accepted by the compiled comparison; {refused} refused\n",
            records + accepted - by_compiler,
            accepted - by_compiler
        );
        let printed = fs::read_to_string(ran.root.join("stdout")).unwrap();
        assert!(printed.contains(&line), "{}: {printed}", ran.at);
        [undecided, records, accepted, by_compiler, refused]
    };
    let no_moved_name = |ran: &Ran| {
        get_u64(get_field(&ran.summary, "emitted_readers").unwrap(), "no_moved_name").unwrap()
    };
    for standard in ["c++20", "c++23"] {
        for compiler in compilers() {
            for mode in [ENGINE, LADDERS] {
                let options = [mode, "--closed-world"];
                let ran = right.run(&compiler, standard, &options);
                moved(&ran, &compiler, standard, [7, 7]);
                assert_eq!(sum(&ran), [1, 1, 2, 1, 0], "{}", ran.at);
                let ran = unnamed.run(&compiler, standard, &options);
                moved(&ran, &compiler, standard, [7, 7]);
                assert_eq!(sum(&ran), [2, 1, 3, 2, 0], "{}", ran.at);
                assert_eq!(no_moved_name(&ran), 1, "{}", ran.at);
                let ran = refused.run(&compiler, standard, &options);
                if mode == LADDERS {
                    left_open(&ran, "a string constant changed, ");
                    assert_eq!(sum(&ran), [2, 1, 2, 1, 1], "{}", ran.at);
                    assert_eq!(no_moved_name(&ran), 0, "{}", ran.at);
                } else {
                    // The function with the string stays, and the class of `n.cpp`
                    // moves as before.
                    moved(&ran, &compiler, standard, [7, 7]);
                    assert_eq!(sum(&ran), [2, 1, 3, 2, 0], "{}", ran.at);
                    assert_eq!(no_moved_name(&ran), 1, "{}", ran.at);
                }
            }
        }
    }
}

/// Nothing is published, as the comparison refused `m.cpp`.
pub(super) fn left_out(ran: &Ran, why: &str) {
    assert_eq!(ran.patch, "", "{}", ran.at);
    let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}: {}", ran.at, ran.said) };
    let reason = get_str(reader, "reason").unwrap();
    assert!(reason.contains(why), "{}: {reason}", ran.at);
}

/// §3 as WP-907 has it: equal code in which no moved name stands decides the
/// reader too, as every undecided row is equal. The value is the
/// one that the move changes with GCC if the namespace has a `k`.
#[test]
fn wp907_a_comparison_of_nothing_that_moved_decides_the_reader() {
    let rest = "int main() { char a[ASK]; return sizeof a; }\n";
    for compiler in compilers() {
        for mode in [ENGINE, LADDERS] {
            let case = asking("nothing", "other", "", VALUES, rest);
            let ran = case.run(&compiler, "c++23", &[mode, "--closed-world"]);
            moved(&ran, &compiler, "c++23", [7, 7]);
        }
    }
}

const STD: &str = "#include <string>\n#include <vector>\n";

/// A right image whose reader includes the C++ library. The new namespace has
/// names of its own, and no optimisation is on unless `options` say so.
fn with_library(compiler: &Compiler, standard: &str, mode: &str, options: &[&str]) -> Ran {
    let dep = "#pragma once
namespace acme { struct Old { int o = 1; }; inline int g(Old) { return 2; } }
";
    let main = format!(
        "{STD}#include <memory>
#include \"dep/d.h\"
namespace legacy {{ struct W {{ int v = 7; }};
inline int f(const std::string &s) {{ return (int)s.size(); }} }}
int main() {{ std::vector<legacy::W> w(1); auto p = std::make_unique<legacy::W>(w[0]); return p->v + legacy::f(\"\") + acme::g({{}}) - 2; }}
"
    );
    let level = [options, &["-c"]].concat().join("\", \"");
    let case = Case::new("library", &[("dep/d.h", dep), ("m.cpp", &main)]);
    case.run_with(compiler, standard, &[mode, "--closed-world"], &format!("\"{level}\""))
}

/// The word that gives GCC 13 its own library. The front end reads that of the
/// newest GCC there is, so this names a root that has no other.
fn only_gcc_13(root: &Path) -> String {
    let versions = root.join(format!("usr/lib/gcc/{}-linux-gnu", std::env::consts::ARCH));
    fs::create_dir_all(&versions).unwrap();
    let real = Path::new("/").join(versions.strip_prefix(root).unwrap());
    std::os::unix::fs::symlink(real.join("13"), versions.join("13")).unwrap();
    std::os::unix::fs::symlink("/usr/include", root.join("usr/include")).unwrap();
    format!("--sysroot={}", root.display())
}

/// §1: the headers of the C++ library have such rows by the hundred.
#[test]
fn wp794_the_library_holds_no_reader_back() {
    let root = test_root("wp794-only-gcc-13");
    let old = only_gcc_13(&root);
    for compiler in compilers() {
        let options = match compiler.name {
            "clang" => &[][..],
            "gcc-13" => &["-O2", &old],
            _ => &["-O2"],
        };
        // A run takes long, so each standard has a mode of its own.
        for (standard, mode) in [("c++23", ENGINE), ("c++20", LADDERS)] {
            let ran = with_library(&compiler, standard, mode, options);
            moved(&ran, &compiler, standard, [7, 7]);
            decided(&ran);
        }
    }
}

/// §5: without optimisation GCC writes the constructor of the `std::tuple` in
/// `std::unique_ptr` out under a symbol that the front end does not give. GCC 13
/// leaves the type of a template parameter out of it. GCC 14 gives the symbol
/// with the constraint a second one without it, by `.set`. They are paired by
/// their order (WP-862), and the image of [`with_library`] is published.
#[test]
fn wp862_a_constructor_of_the_library_with_a_condition_is_published() {
    let root = test_root("wp794-only-gcc-13");
    let old = only_gcc_13(&root);
    for gcc in gccs("a constructor of the library with a condition") {
        let options = if gcc.name == "gcc-13" { &["-O0", old.as_str()][..] } else { &["-O0"] };
        for (standard, mode) in [("c++23", ENGINE), ("c++20", LADDERS)] {
            let ran = with_library(&gcc, standard, mode, options);
            moved(&ran, &gcc, standard, [7, 7]);
            decided(&ran);
            assert!(by_order(&ran, "elsewhere")[0] > 0, "{}", ran.at);
        }
    }
}

/// Five rows that verify cannot decide, the same in every image.
const UNDECIDED: &str = "template <class L> constexpr int one(L) { return 1; }
inline int undecided() { char a[([] { struct L { }; return one(L{}); }())]; return sizeof a - 1; }
";

/// §1: readers whose first image has a `using namespace` of a namespace that
/// is not there yet. Edits cure that in the second image, and only equal
/// undecided rows are left. `legacy` stays in a file of its own. Each
/// program has the shape of one that a real tree has.
#[test]
fn wp794_a_reader_cured_in_the_second_image_is_published() {
    let programs = [
        (
            "nested-directive",
            "namespace legacy { struct Twine { int v; };
namespace yaml { struct Node { int n = 7; int get(); }; } }",
            "using namespace legacy;
using namespace yaml;
int Node::get() { return n; }
int main() { Twine t{0}; return Node().get() + t.v; }",
        ),
        (
            "qualified-result",
            "namespace legacy { template <class T> struct Expected { T v; };
namespace remarks { struct Ser { int n = 7; }; Expected<Ser *> create(); } }",
            "using namespace legacy;
using namespace legacy::remarks;
Expected<Ser *> remarks::create() { static Ser one; return {&one}; }
int main() { return create().v->n; }",
        ),
        (
            "sorted-list",
            "namespace legacy { struct Stat { int v; }; void add(Stat *); }
template <class T, class F> T *least(T **all, F less) { return all[less(all[1], all[0])]; }",
            "using namespace legacy;
static Stat *all[2];
static int n;
void legacy::add(Stat *s) { all[n++] = s; }
int main() {
  Stat a{9}, b{7};
  add(&a), add(&b);
  return least(all, [](const Stat *a, const Stat *b) { return a->v < b->v; })->v;
}",
        ),
        (
            "optional-member",
            "template <class T> struct Maybe { bool set = false; T v{}; T or_(T w) const { return set ? v : w; } };
namespace legacy { namespace remarks { struct R { Maybe<int> h; int hot() const; }; } }",
            "using namespace legacy;
using namespace legacy::remarks;
int R::hot() const { return h.or_(7); }
int main() { return R{}.hot(); }",
        ),
        (
            "case-macro",
            "namespace legacy { struct Out { int n = 0; };
namespace ms { enum class Q { a, b }; struct N { void out(Out &) const; Q q; }; } }",
            "using namespace legacy;
using namespace ms;
#define CASE(E, V, D) case E::V: o.n += D; break;
void N::out(Out &o) const { switch (q) { CASE(Q, a, 1) CASE(Q, b, 7) } }
int main() { Out o; N{Q::b}.out(o); return o.n; }",
        ),
        (
            "specialised-traits",
            "namespace legacy { namespace yaml { template <class T> struct Traits; }
namespace msgpack { struct Doc { int v = 7; }; } }",
            "using namespace legacy;
using namespace msgpack;
namespace { struct Scalar : Doc { }; }
namespace legacy { namespace yaml {
template <> struct Traits<Scalar> { static int out(const Scalar &s) { return s.v; } }; } }
int main() { return yaml::Traits<Scalar>::out({}); }",
        ),
        (
            "registry-macro",
            "namespace legacy { template <class T> struct Registry { static T *first; };
struct GC { GC(); int v; }; using GCReg = Registry<GC>; }
#define INSTANTIATE(R) namespace legacy { \\
template <class T> T *Registry<T>::first; template struct Registry<R::type>; }
namespace legacy { struct Tag { using type = GC; }; }",
            "using namespace legacy;
INSTANTIATE(Tag)
GC::GC() : v(7) {}
int main() { GC g; GCReg::first = &g; return GCReg::first->v; }",
        ),
        (
            "local-static",
            "namespace legacy { struct Timer { int v = 7; }; int &deflt(); }",
            "using namespace legacy;
namespace { struct G { G() : s(0) {} int s; }; }
static G &g() { static G x; return x; }
int &legacy::deflt() { return g().s; }
int main() { Timer t; return t.v + deflt(); }",
        ),
    ];
    let keep = "#pragma once\nnamespace legacy { inline int stays() { return 0; } }\n";
    let own = "#include \"dep/keep.h\"\nint keep() { return legacy::stays(); }\n";
    let compilers = compilers();
    for (n, (tag, header, main)) in programs.into_iter().enumerate() {
        let header = format!("#pragma once\n{UNDECIDED}{header}\n");
        let main = format!("#include \"l.h\"\nint more = undecided();\n{main}\n");
        let files = [("dep/keep.h", keep), ("keep.cpp", own), ("l.h", &header), ("m.cpp", &main)];
        let case = Case::new(tag, &files);
        for (i, compiler) in compilers.iter().enumerate() {
            let mode = if (n + i) % 2 == 0 { ENGINE } else { LADDERS };
            let ran = case.run(compiler, "c++23", &[mode, "--closed-world"]);
            moved(&ran, compiler, "c++23", [7, 7]);
            decided(&ran);
        }
    }
}

/// A constant that is taken from the rows that verify cannot decide, and the
/// text of a call beside it: `legacy::f(1)` has 12 characters and
/// `acme::f(1)` has 10, and so have the constants.
fn sized(name: &str, rest: &str) -> Case {
    let f = "inline int f(int) { return 0; }";
    let text = "#define TEXT(x) #x
int said(const char *s, int v) { return s[0] == 0 ? 1 : v; }
";
    asking("sized", name, f, ("12", "10"), &format!("{text}{rest}"))
}

/// §4: a number that changed is a difference, also where a text changed its
/// length in just that way: the wrong image is refused without and with
/// optimisation.
#[test]
fn wp794_a_number_away_from_its_text_is_no_length() {
    let _back_out = back_out::back_out();
    let rest =
        "int main() { char a[ASK]; return sizeof a + said(TEXT(legacy::f(1)), legacy::f(1)); }\n";
    for compiler in gccs("a constant like the length of a text") {
        for standard in ["c++20", "c++23"] {
            for level in ["\"-O0\", \"-c\"", "\"-O2\", \"-c\""] {
                let options = [ENGINE, "--closed-world"];
                let ran = sized("k", rest).run_with(&compiler, standard, &options, level);
                assert_eq!(ran.patch, "", "{}: {}", ran.at, ran.said);
                let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}", ran.said) };
                let why = get_str(reader, "reason").unwrap();
                assert!(why.contains(OTHER), "{}: {why}", ran.at);
            }
        }
    }
}

/// §6, KNOWN WRONG: what no command emits is not compared. A function that
/// nobody calls, a template that nobody instantiates, a member that nobody
/// uses and a constant that nobody reads are published although GCC gives
/// another value: 7 before the move and 50 after it for the first later
/// caller. The program itself returns 7 before and after. A body that any
/// command of the database emits is compared there.
#[test]
fn known_wrong_wp794_what_nobody_emits_is_not_compared() {
    let _back_out = back_out::back_out();
    let forms = [
        ("function", "inline int never() { char a[ASK]; return sizeof a; }", "never()", true),
        (
            "template",
            "template <class T> int never() { char a[ASK]; return sizeof a; }",
            "never<int>()",
            true,
        ),
        (
            "member",
            "struct Box { char a[ASK]; int size() { return sizeof a; } };",
            "Box().size()",
            true,
        ),
        // Verify accepts this one, and GCC emits the constant.
        ("constant", "constexpr int never = ASK;", "never", false),
    ];
    for standard in ["c++20", "c++23"] {
        for (tag, never, call, undecided) in forms {
            let main = "int main() { return 7 + legacy::g(); }\n";
            for compiler in compilers() {
                let case = asking(tag, "k", G, VALUES, &format!("{never}\n{main}"));
                let ran = case.run(&compiler, standard, &[ENGINE, "--closed-world"]);
                if undecided {
                    decided(&ran);
                } else if compiler.name != "clang" {
                    left_out(&ran, OTHER);
                    continue;
                }
                let trees = moved(&ran, &compiler, standard, [7, 7]);
                // The later caller, before and after.
                for (tree, by_gcc) in trees.iter().zip([7, 50]) {
                    let main = tree.join("m.cpp");
                    let text = fs::read_to_string(&main).unwrap();
                    let (rest, _) = text.rsplit_once("return 7 + ").unwrap();
                    fs::write(&main, format!("{rest}return {call}; }}\n")).unwrap();
                    let want = if compiler.name == "clang" { 7 } else { by_gcc };
                    assert_eq!(value(&compiler, standard, tree, "-O0"), want, "{}", ran.at);
                }
            }
        }
    }
}

/// §3: a constant that is no length and stands beside the text, with the
/// length of that text before and after: 12 and 10 with GCC. That image is
/// refused for the number. In every other the number stays 12 and only the
/// text changes, which is that of a printed argument (`WP-713.md` §4).
#[test]
fn wp794_a_constant_like_the_length_beside_its_text() {
    let _back_out = back_out::back_out();
    let rest = "#define SAID(x, n) (said(#x, n) + x)
int main() { char a[ASK]; return SAID(legacy::f(1), sizeof a); }
";
    for compiler in compilers() {
        for name in ["k", "other"] {
            let ran = sized(name, rest).run(&compiler, "c++23", &[ENGINE, "--closed-world"]);
            if name == "k" && compiler.name != "clang" {
                left_open(&ran, "the operand 12 became 10");
            } else {
                moved(&ran, &compiler, "c++23", [12, 12]);
            }
        }
    }
}

/// §3: the text of a printed argument beside equal undecided rows. The comparison
/// accepts it (`WP-713.md` §4), so it decides the reader.
#[test]
fn wp794_a_printed_text_beside_undecided_rows_is_published() {
    let rest = "#define TRY(x) said(#x, x)
int said(const char *s, int v) { return s[0] == 0 ? 1 : v; }
int main() { char a[ASK]; return sizeof a + TRY(legacy::g()); }
";
    let case = asking("printed", "other", G, VALUES, rest);
    for standard in ["c++20", "c++23"] {
        for compiler in compilers() {
            for mode in [ENGINE, LADDERS] {
                let ran = case.run(&compiler, standard, &[mode, "--closed-world"]);
                moved(&ran, &compiler, standard, [7, 7]);
            }
        }
    }
}

/// §3: a changed text beside equal undecided rows, which the compiler makes. The
/// image is right, and the program without the text is published
/// ([`wp794_equal_undecided_rows_are_decided_by_the_compiler`]). The comparison
/// does not accept such a text, so it does not decide the reader, and no
/// option does.
#[test]
fn wp794_a_changed_text_beside_undecided_rows_is_refused() {
    let _back_out = back_out::back_out();
    let rest = "int said(const char *s, int v) { return s[0] == 0 ? 1 : v; }
template <class T> int g() { return said(__PRETTY_FUNCTION__, 0); }
int main() { char a[ASK]; return sizeof a + g<legacy::E>(); }
";
    let case = asking("text", "other", "", VALUES, rest);
    let text = "T = legacy::E]\" -> \"int g() [";
    for standard in ["c++20", "c++23"] {
        for compiler in compilers() {
            for mode in [ENGINE, LADDERS] {
                for released in [&[][..], &["--publish-unconfirmed=MAIN"]] {
                    let options = [&[mode, "--closed-world"], released].concat();
                    let ran = case.run(&compiler, standard, &options);
                    left_open(&ran, TEXTS);
                    left_open(&ran, text);
                    let [reader] = rows(&ran.summary, "unconfirmed") else { unreachable!() };
                    // The engine then lets all stay that the file reads.
                    let now = if mode == LADDERS { "refused" } else { "unchanged" };
                    assert_eq!(get_str(reader, "now"), Some(now), "{}", ran.at);
                }
            }
        }
    }
}

/// A program in `dir` that runs `compiler` with `flag` too, and says of itself
/// `version` if there is one.
pub(super) fn wrapper(
    dir: &Path,
    compiler: &Compiler,
    flag: &str,
    version: Option<&str>,
) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let program = dir.join(if version.is_some() { "other-g++" } else { "own-g++" });
    let said = version.map_or_else(String::new, |version| {
        // The other lines are those by which one knows a GCC.
        let cc = compiler.path.display();
        format!(
            "if [ \"$*\" = --version ]; then echo '{version}'; {cc} --version | tail -n +2; exit 0; fi\n"
        )
    });
    let text = format!("#!/bin/sh\n{said}exec {} {flag} \"$@\"\n", compiler.path.display());
    fs::write(&program, text).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    program
}

/// §2: `--compiler` names a script that runs the same GCC with one more flag.
/// It says the family and the major version of the command's own, so what it
/// emits decides the reader: the right image is published, and the wrong one of
/// the same rows is refused. One that says another major version ends the run
/// at its start. Where an option takes it all the same, it decides nothing,
/// though it emits the same.
#[test]
fn wp794_a_wrapper_of_the_same_compiler_decides() {
    let _back_out = back_out::back_out();
    let dir = test_root("wp794-wrappers");
    for gcc in gccs("a wrapper of the compiler") {
        let written = gcc.path.display();
        let dir = dir.join(gcc.name);
        fs::create_dir_all(&dir).unwrap();
        let own = wrapper(&dir, &gcc, "-fno-ident", None);
        let named = format!("{written}={}", own.display());
        let other = wrapper(&dir, &gcc, "-fno-ident", Some("g++ (GCC) 99.1.0"));
        let another = format!("{written}={}", other.display());
        let allowed = format!("--allow-not-compiled={written}");
        for standard in ["c++20", "c++23"] {
            for mode in [ENGINE, LADDERS] {
                let options = [mode, "--closed-world", "--compiler", &named];
                let ran = array("other").run(&gcc, standard, &options);
                moved(&ran, &gcc, standard, [7, 7]);
                decided(&ran);
                let [row] = rows(&ran.summary, "emitted") else { panic!("{}", ran.said) };
                assert_eq!(get_str(row, "compiler"), own.to_str(), "{}", ran.at);
                assert_eq!(get_field(row, "instead"), Some(&Value::Null), "{}", ran.at);
                left_open(&array("k").run(&gcc, standard, &options), OTHER);

                let options = [mode, "--closed-world", "--compiler", &another];
                let case = array("other");
                let root = test_root(&format!("wp794-wrapper-{}-{standard}{mode}", gcc.name));
                let extra = [("dep/dep.h", case.file("dep/dep.h"))];
                let given = (&options[..], standard);
                let (code, said) =
                    run_text(&root, "40", case.file("m.cpp"), "", &extra, given, |db| {
                        compiled_by(db, gcc.path.to_str().unwrap());
                    });
                let why = format!("`--compiler {another}`: another major version than ");
                assert!(code == 3 && said.contains(&why), "{code}: {said}");
                assert!(!root.join("final.patch").exists(), "{said}");

                let options = [&options[..], &[&allowed]].concat();
                let ran = case.run(&gcc, standard, &options);
                left_open(&ran, "only the compiler of the command decides it, not ");
            }
        }
    }
}

/// §5: the wrong image calls another template, whose symbol a demangler prints
/// alike (`_ZN4acme3canI1FciEEiT1_` for `_ZN4acme3canI1FciEEii`). The front end
/// says which symbol of the image is which of the source, and it is refused.
#[test]
fn wp794_another_template_of_the_same_text() {
    let _back_out = back_out::back_out();
    let header = "#pragma once
#include \"dep/dep.h\"
template <class T> T &&dv();
struct F { template <class T> auto operator()(T x) const -> decltype(k({}, x), char()); };
namespace legacy {
struct E : B { int v; };
template <class U, class V = decltype(dv<U>()(dv<E>())), class N = int> int can(int);
template <class U, class V = char, class N = int> int can(N);
}
";
    let body = |parameter: &str, value: i32| {
        format!(
            "struct F;
namespace legacy {{
template <class U, class V, class N> int can({parameter}) {{ return {value}; }}
template int can<F, char, int>(int);
}}
"
        )
    };
    let main = "#include \"l.h\"
template <class L> constexpr int one(L) { return 1; }
int main() {
  char a[([] { struct L { }; return one(L{}); }())];
  return legacy::can<F>(0) + sizeof a - 1;
}
";
    let (first, second) = (body("int", 7), body("N", 50));
    for name in ["k", "other"] {
        let files = [
            ("dep/dep.h", &*dep(name)),
            ("l.h", header),
            ("first.cpp", &first),
            ("second.cpp", &second),
            ("m.cpp", main),
        ];
        let case = Case::new(&format!("same-text-{name}"), &files);
        for compiler in gccs("another template of the same text") {
            let ran = case.run(&compiler, "c++23", &[ENGINE, "--closed-world"]);
            if name == "k" {
                // The rest of the instruction is the machine's: `call ...@PLT`, `bl ...`.
                left_open(&ran, " _ZN6legacy3canI1FciEEii");
                left_open(&ran, " _ZN4acme3canI1FciEEiT1_");
            } else {
                moved(&ran, &compiler, "c++23", [7, 7]);
                decided(&ran);
            }
        }
    }
}

fn kept(tag: &str, dep: &str, more: &str, call: &str) -> Case {
    let dep = format!("#pragma once\n{dep}\n");
    let header = format!(
        "#pragma once\n{more}#include \"dep/d.h\"\nnamespace legacy {{ inline int mv() {{ return 1; }} }}\n"
    );
    let main = format!(
        "#include \"l.h\"\nusing namespace legacy;\nint main() {{ return {call} + mv(); }}\n"
    );
    Case::new(&format!("kept-{tag}"), &[("dep/d.h", &dep), ("l.h", &header), ("m.cpp", &main)])
}

const OLD: &str = "namespace legacy { inline int old() { return 4; } }";

/// The words of a command for `-c`, with the option that gives GCC 13 the
/// library that it reads itself ([`only_gcc_13`], in `root`).
fn with_its_library(compiler: &Compiler, root: &Path) -> String {
    if compiler.name != "gcc-13" {
        return "\"-c\"".to_owned();
    }
    format!("\"--sysroot={}\", \"-c\"", root.display())
}

/// WP-255 and §1: a part of `legacy` stays, so its directive stays beside a
/// new one. The first is a cleared row and the library brings undecided ones:
/// the two do not stand in each other's way.
#[test]
fn wp794_a_kept_directive_beside_undecided_rows_is_published() {
    let dep = format!("{OLD}\nnamespace acme {{ struct Z {{}}; }}");
    let compilers = compilers();
    let root = test_root("wp794-kept-only-gcc-13");
    only_gcc_13(&root);
    for (tag, more) in [("plain", ""), ("rows", UNDECIDED), ("library", STD)] {
        let case = kept(tag, &dep, more, "old()");
        for (standard, mode) in [
            ("c++17", LADDERS),
            ("c++20", ENGINE),
            ("c++23", ENGINE),
            ("c++23", LADDERS),
            ("c++23", ORDINARY),
        ] {
            // The library has undecided rows from C++20 on. A run with it takes
            // long, so each standard has a mode of its own.
            if tag == "library"
                && ![("c++20", ENGINE), ("c++23", LADDERS)].contains(&(standard, mode))
            {
                continue;
            }
            for compiler in &compilers {
                let options: Vec<_> = mode.split_whitespace().chain(["--closed-world"]).collect();
                let level = with_its_library(compiler, &root);
                let ran = case.run_with(compiler, standard, &options, &level);
                let both = "+using namespace legacy; using namespace ::acme;";
                assert!(ran.patch.contains(both), "{}: {}", ran.at, ran.said);
                moved(&ran, compiler, standard, [5, 5]);
                if tag != "plain" && mode != ORDINARY {
                    decided(&ran);
                }
            }
        }
    }
}

/// The wrong twins: with the second directive a name of the first is found
/// twice, or is another function, which returns 9 and not 4. No image has both
/// directives and the name as it was. The engine writes `legacy::old` beside them
/// (WP-896). What is published returns 5 as before.
#[test]
fn wp794_a_kept_directive_that_finds_another_name_is_refused() {
    let programs = [
        ("lost", format!("{OLD}\nnamespace acme {{ inline int old() {{ return 9; }} }}"), "old()"),
        (
            "other",
            "namespace legacy { inline int old(long) { return 4; } }
namespace acme { inline int old(int) { return 9; } }"
                .to_owned(),
            "old(0)",
        ),
    ];
    let compilers = compilers();
    let root = test_root("wp794-kept-wrong-only-gcc-13");
    only_gcc_13(&root);
    for (tag, dep, call) in programs {
        for (rows, more) in [("rows", UNDECIDED), ("library", STD)] {
            let case = kept(&format!("{tag}-{rows}"), &dep, more, call);
            for compiler in &compilers {
                for (standard, mode) in [("c++20", LADDERS), ("c++23", ENGINE), ("c++23", LADDERS)]
                {
                    // A run with the library takes long, above all in the engine.
                    if rows == "library" && (tag == "lost" || mode == ENGINE) {
                        continue;
                    }
                    let level = with_its_library(compiler, &root);
                    let ran = case.run_with(compiler, standard, &[mode, "--closed-world"], &level);
                    let both = "using namespace legacy; using namespace ::acme;";
                    let qualified = ran.patch.contains(&format!("return legacy::{call} + mv();"));
                    assert_eq!(
                        ran.patch.contains(both),
                        mode == ENGINE,
                        "{}: {}",
                        ran.at,
                        ran.patch
                    );
                    assert_eq!(qualified, mode == ENGINE, "{}: {}", ran.at, ran.patch);
                    let source = ran.root.join("src");
                    assert_eq!(value(compiler, standard, &source, "-O0"), 5, "{}", ran.at);
                    if !ran.patch.is_empty() {
                        moved(&ran, compiler, standard, [5, 5]);
                    }
                }
            }
        }
    }
}

/// What `slip verify` says of the images one could write by hand for the
/// program above. It has no compiler to ask, so it refuses both.
#[test]
fn wp794_verify_alone_still_refuses_the_kept_directive() {
    let dep = format!("#pragma once\n{OLD}\nnamespace acme {{ struct Z {{}}; }}\n");
    let source = format!(
        "{STD}#include \"dep/dep.h\"
namespace legacy {{ inline int mv() {{ return 1; }} }}
using namespace legacy;
int main() {{ return old() + mv(); }}
"
    );
    let moved = source.replace("namespace legacy {", "namespace acme {");
    let both =
        moved.replace("using namespace legacy;", "using namespace legacy; using namespace ::acme;");
    let alone = moved.replace("+ mv()", "+ ::acme::mv()");
    let mut totals = Vec::new();
    for (tag, image) in [("both", both), ("alone", alone)] {
        let (report, values) = image_report(&[], tag, "c++23", [&source, &image], &dep);
        assert_eq!(values, [5], "{tag}");
        assert_eq!(get_str(&report, "verdict"), Some("not_verified"), "{tag}");
        let undecided = |f: &String| f.starts_with("derived_indeterminate ");
        let (rows, rest): (Vec<_>, _) = findings_of(&report).into_iter().partition(undecided);
        assert!(!rows.is_empty(), "{tag}");
        // With both directives verify has nothing against the image but the
        // rows. The pair is there only where the old directive stands alone.
        let pair = [
            "removed <using_directive legacy>",
            "added <using_directive legacy (the part the rule leaves)>",
        ];
        assert_eq!(rest, if tag == "both" { &[][..] } else { &pair[..] }, "{tag}");
        let only = get_field(&report, "observers").and_then(|o| get_u64(o, "indeterminate_only"));
        assert_eq!(only, Some(u64::from(tag == "both")), "{tag}");
        totals.push(get_field(&report, "findings").and_then(|f| get_u64(f, "total")).unwrap());
    }
    // The rows are those of the library, 447 with the headers of GCC 14.
    assert!(totals[0] > 100 && totals[1] == totals[0] + 2, "{totals:?}");
}

/// WP-713: a class stays, and the enumeration that an attribute of its member
/// names moves. The front end respells the name in the attribute. Clang takes it
/// so. GCC 13 and 14 ignore the attribute as the source has it, and reject the
/// new spelling (`wp860_known_limit_*` in `preferred_type.rs`).
fn preferred(tag: &str, other: &str, files: &[(&'static str, &str)]) -> Case {
    let main = format!(
        "{other}namespace legacy {{
enum class kind {{ a, b }};
struct holder {{
  __attribute__((preferred_type(kind))) unsigned bits : 3;
}};
}}
int main() {{ legacy::holder h{{}}; h.bits = unsigned(legacy::kind::b); return h.bits + legacy::other(); }}
"
    );
    let tag = format!("preferred-{tag}");
    let files = [&[("dep/dep.h", ""), ("m.cpp", &main)], files].concat();
    Case { policy: "stay legacy::holder\n", ..Case::new(&tag, &files) }
}

const ALL_STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const NO_COMPILE: &str = "does not compile";
const REJECTS: &str = "expected primary-expression";

/// The image that GCC refuses is not published. The other mover is in the
/// same file and does not move either.
#[test]
fn wp794_a_name_in_a_preferred_type_attribute_holds_back_its_file() {
    let _back_out = back_out::back_out();
    let other = "namespace legacy { inline int other() { return 0; } }\n";
    let case = preferred("one", other, &[]);
    for standard in ALL_STANDARDS {
        for compiler in compilers() {
            for mode in [ENGINE, LADDERS] {
                let ran = case.run(&compiler, standard, &[mode]);
                if compiler.name == "clang" {
                    moved(&ran, &compiler, standard, [1, 1]);
                    assert_eq!(movers(&ran.summary), Some(2), "{}", ran.at);
                } else {
                    left_out(&ran, NO_COMPILE);
                    left_out(&ran, REJECTS);
                    let source = ran.root.join("src");
                    assert_eq!(value(&compiler, standard, &source, "-O0"), 1, "{}", ran.at);
                }
            }
        }
    }
}

/// With the other mover in a header of its own the engine moves that alone.
/// The ladders publish nothing.
#[test]
fn wp794_a_name_in_a_preferred_type_attribute_leaves_the_other_file_free() {
    let _back_out = back_out::back_out();
    let header = "#pragma once\nnamespace legacy { inline int other() { return 0; } }\n";
    let case = preferred("two", "#include \"o.h\"\n", &[("o.h", header)]);
    for standard in ALL_STANDARDS {
        for compiler in compilers() {
            for mode in [ENGINE, LADDERS] {
                let ran = case.run(&compiler, standard, &[mode]);
                let clang = compiler.name == "clang";
                if !clang && mode == LADDERS {
                    left_out(&ran, NO_COMPILE);
                    left_out(&ran, REJECTS);
                    continue;
                }
                moved(&ran, &compiler, standard, [1, 1]);
                let both = if clang { 2 } else { 1 };
                assert_eq!(movers(&ran.summary), Some(both), "{}", ran.at);
                assert_eq!(ran.patch.contains("acme::kind::b"), clang, "{}", ran.patch);
                if !clang {
                    let [reader] = rows(&ran.summary, "unconfirmed") else {
                        panic!("{}", ran.said)
                    };
                    let why = get_str(reader, "reason").unwrap();
                    assert!(why.contains(NO_COMPILE) && why.contains(REJECTS), "{}: {why}", ran.at);
                }
            }
        }
    }
}
