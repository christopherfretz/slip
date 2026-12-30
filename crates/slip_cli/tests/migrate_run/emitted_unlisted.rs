//! A command whose compiler reads a file that the front end does not read for
//! it (`spec/landed/migrate/WP-713.md` §1). Here a branch on a macro of g++
//! leads to it. No edit reaches such a command by the front end's list, and
//! verify has nothing to refuse; the comparison asks the compiler.

use super::emitted_images::{Compiler, clang, compiled_by, gccs};
use super::wp438_judge::run_text;
use super::wp463_ladders::rows;
use super::*;

const LADDERS: [&str; 2] = ["--site-ladders", "--judged-control"];
const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

/// `f` moves, and `free` with it, which the other command has nothing to do
/// with.
const MAIN: &str = "#include \"lib.h\"
namespace legacy { int free() { return 0; } }
int a() { return CALL + legacy::free(); }
";
const LIBRARY: &str = "#pragma once
namespace legacy { inline int f(int) { return 7; } }
#define CALL legacy::f(1)
";
/// Read-only, so this `f` stays in every image.
const ANY: &str = "#pragma once
namespace legacy { template <class... T> int f(T...) { return 50; } }
";

/// A program of two commands, `m.cpp` and the one that only g++ leads to
/// `lib.h`.
struct Program<'a> {
    tag: &'a str,
    /// The path of the second file. In `dep` it is read-only, and the run
    /// says that it has every build of it.
    file: &'a str,
    text: &'a str,
}

struct Ran {
    at: String,
    root: case_scratch::Scratch,
    code: i32,
    said: String,
    summary: Value,
    patch: String,
}

impl Program<'_> {
    fn run(&self, compiler: &Compiler, standard: &str, mode: &str) -> Ran {
        let ran = self.run_edited(compiler, standard, mode, |_| {}, |_| None);
        assert_eq!(ran.code, 0, "{}: {}", ran.at, ran.said);
        ran
    }

    /// `edit` changes the database, and `option` gives one for the root of the
    /// run.
    fn run_edited(
        &self,
        compiler: &Compiler,
        standard: &str,
        mode: &str,
        edit: impl Fn(&Path),
        option: impl Fn(&Path) -> Option<String>,
    ) -> Ran {
        let at = format!("wp713-unlisted-{}-{}-{standard}{mode}", self.tag, compiler.name);
        let root = test_root(&at);
        let option = option(&root);
        let mode = Some(mode).filter(|m| !m.is_empty());
        let options: Vec<_> = mode.into_iter().chain(option.as_deref()).collect();
        let files = [
            ("lib.h", LIBRARY),
            ("other.h", "#pragma once\n#define CALL 7\n"),
            ("dep/any.h", ANY),
            (self.file, self.text),
        ];
        let (code, said) = run_text(&root, "20", MAIN, "", &files, (&options, standard), |db| {
            compiled_by(db, compiler.path.to_str().unwrap());
            edit(db);
        });
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
        Ran { at, root, code, said, summary, patch }
    }

    /// The value of the source, and that of the published image.
    fn values(&self, ran: &Ran, compiler: &Compiler, standard: &str) -> [Option<i32>; 2] {
        let src = ran.root.join("src");
        let image = ran.root.join("image");
        fs::create_dir_all(image.join("dep")).unwrap();
        for file in ["m.cpp", "lib.h", "other.h", "dep/any.h", self.file] {
            fs::copy(src.join(file), image.join(file)).unwrap();
        }
        let vfs = json::parse(&fs::read(ran.root.join("vfs.json")).unwrap()).unwrap();
        for file in rows(&vfs, "roots").iter().flat_map(|dir| rows(dir, "contents")) {
            let [name, text] = ["name", "external-contents"].map(|k| get_str(file, k).unwrap());
            fs::copy(text, image.join(name)).unwrap();
        }
        [src, image].map(|tree| {
            let mut build = (compiler.build)();
            build.arg(format!("-std={standard}")).arg("-w");
            build.args([tree.join("m.cpp"), tree.join(self.file)]);
            let out = build.arg("-o").arg(ran.root.join("prog")).output().unwrap();
            assert!(out.status.success(), "{}: {}", ran.at, String::from_utf8_lossy(&out.stderr));
            proc::program(ran.root.join("prog")).status().unwrap().code()
        })
    }
}

impl Ran {
    /// What the comparison says of `file`, if it was asked for it.
    fn answer(&self, file: &str) -> Option<&Value> {
        let of = |row: &&Value| get_str(row, "main").unwrap().ends_with(&format!("/{file}"));
        rows(&self.summary, "emitted").iter().find(of)
    }
}

/// `legacy::f(1)` is the function of `lib.h` before the move and the template
/// of the read-only header after it, 7 and 50. The includes are those of g++.
fn calls(up: &str, any: &str, include: &str) -> String {
    let include = include.replace("lib.h", &format!("{up}lib.h"));
    format!(
        "#include \"{any}\"\n#if __GNUC__ >= 13\n{include}\n#endif\n\
         int main() {{ return legacy::f(1); }}\n"
    )
}

const FORMS: [(&str, &str); 2] =
    [("direct", "#include \"lib.h\""), ("macro", "#define LIBRARY \"lib.h\"\n#include LIBRARY")];

/// Runs `check` for the wrong program in both forms, as a file that the run
/// may edit and as one that it may not.
fn each_wrong(standard: &str, modes: &[&str], check: impl Fn(&Program<'_>, &Compiler, &str, Ran)) {
    for compiler in gccs("a branch on a macro of g++") {
        for (form, include) in FORMS {
            for (place, file, up, any) in
                [("owned", "x.cpp", "", "dep/any.h"), ("read-only", "dep/x.cpp", "../", "any.h")]
            {
                let text = calls(up, any, include);
                let program = Program { tag: &format!("{form}-{place}"), file, text: &text };
                for mode in modes {
                    let ran = program.run(&compiler, standard, mode);
                    check(&program, &compiler, mode, ran);
                }
            }
        }
    }
}

/// What a reader is refused for that only its compiler leads to `lib.h`.
fn held(program: &Program<'_>, compiler: &Compiler, standard: &str, mode: &str, ran: &Ran) {
    let at = &ran.at;
    let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{at}: {:?}", ran.summary) };
    assert!(get_str(reader, "main").unwrap().ends_with("x.cpp"), "{at}: {reader:?}");
    let why = get_str(reader, "reason").unwrap();
    // The two `f` are paired by their order (WP-862 §1), and differ.
    assert!(why.starts_with("the compiler emits something else: "), "{at}: {why}");
    // No name is known, so the price is what moves in `lib.h`: `f`, and not
    // `free`, which has nothing to do with the reader.
    let price = ["named_movers", "held_movers"].map(|key| get_u64(reader, key).unwrap());
    let now = get_str(reader, "now");
    if mode == "--judged-control" {
        assert_eq!((price, now), ([0, 1], Some("unchanged")), "{at}");
        assert!(
            ran.patch.contains("+int a() { return CALL + acme::free(); }"),
            "{at}: {}",
            ran.patch
        );
        assert_eq!(program.values(ran, compiler, standard), [Some(7); 2], "{at}");
    } else {
        assert_eq!((price, now, &*ran.patch), ([0, 0], Some("refused"), ""), "{at}");
    }
}

/// §1 and §10: the reader is compared and refused.
#[test]
fn wp713_a_reader_that_only_the_compiler_sees_is_compared() {
    let _back_out = back_out::back_out();
    for standard in STANDARDS {
        each_wrong(standard, &LADDERS, |program, compiler, mode, ran| {
            held(program, compiler, standard, mode, &ran);
        });
    }
}

/// §1, a limit: the command of that reader has an option that its compiler does
/// not know, so nobody says what it reads. By the front end's list no edit
/// reaches it, and that list lacks `lib.h`. Nothing is published, and the run
/// names the reader, the compiler's error and the option. KNOWN WRONG by that
/// option: 7 -> 50, in a build without the compiler's unknown one.
#[test]
fn wp713_a_reader_whose_compiler_gives_no_list_publishes_nothing() {
    let _back_out = back_out::back_out();
    let text = calls("", "dep/any.h", FORMS[0].1);
    let program = Program { tag: "no-list", file: "x.cpp", text: &text };
    let unknown = |db: &Path| {
        let raw = fs::read_to_string(db).unwrap();
        let (head, own) = raw.split_at(raw.find("x.cpp").unwrap());
        let own = own.replacen("\"-c\"", "\"-freflection\", \"-c\"", 1);
        fs::write(db, format!("{head}{own}")).unwrap();
    };
    let option =
        |root: &Path| Some(format!("--publish-unconfirmed={}", root.join("src/x.cpp").display()));
    for compiler in gccs("a branch on a macro of g++") {
        for standard in STANDARDS {
            for mode in LADDERS {
                let ran = program.run_edited(&compiler, standard, mode, unknown, |_| None);
                let (at, said) = (&ran.at, &ran.said);
                assert_eq!((ran.code, &*ran.patch), (0, ""), "{at}: {said}");
                let file = ran.root.join("src/x.cpp").display().to_string();
                let named = |l: &&str| l.starts_with(&format!("not confirmed {file}: "));
                let line = said.lines().find(named).unwrap_or_else(|| panic!("{at}: {said}"));
                assert!(
                    line.contains("the files the compiler reads: does not compile: "),
                    "{line}"
                );
                let option = option(&ran.root).unwrap();
                let end = format!("; nothing is published, {option} publishes it as it is");
                assert!(line.contains("-freflection") && line.ends_with(&end), "{at}: {line}");
            }
            let ran = program.run_edited(&compiler, standard, LADDERS[1], unknown, option);
            assert_eq!(ran.code, 5, "{}: {}", ran.at, ran.said);
            let head = format!("NOT CONFIRMED: 1 commands, {}/src/x.cpp\n", ran.root.display());
            assert!(ran.patch.starts_with(&head), "{}: {}", ran.at, ran.patch);
            assert_eq!(
                program.values(&ran, &compiler, standard),
                [Some(7), Some(50)],
                "{}",
                ran.at
            );
        }
    }
}

/// KNOWN WRONG: a run without ladders has no comparison, and nothing else
/// sees that this command reads `lib.h`.
#[test]
fn wp713_known_wrong_a_reader_that_only_the_compiler_sees_in_the_ordinary_mode() {
    for standard in STANDARDS {
        each_wrong(standard, &[""], |program, compiler, _, ran| {
            let values = program.values(&ran, compiler, standard);
            assert_eq!(values, [Some(7), Some(50)], "{}: {}", ran.at, ran.patch);
        });
    }
}

/// §2: the front end names nothing for this reader in a file that only the
/// compiler reads. `f` is paired by its order (WP-862 §1), and the right twin is
/// published. A file that the image does not change makes it no reader of the
/// image.
#[test]
fn wp862_a_reader_that_only_the_compiler_sees_is_published_if_equal() {
    let of = |file: &str| {
        format!(
            "#if __GNUC__ >= 13\n#include \"{file}\"\n#else\n#define CALL 7\n#endif\n\
             int main() {{ return CALL; }}\n"
        )
    };
    let [changed, unchanged] = ["lib.h", "other.h"].map(of);
    for compiler in gccs("a branch on a macro of g++") {
        for standard in STANDARDS {
            for mode in LADDERS {
                for (tag, text) in [("changed", &changed), ("unchanged", &unchanged)] {
                    let program = Program { tag, file: "x.cpp", text };
                    let ran = program.run(&compiler, standard, mode);
                    let at = &ran.at;
                    let stop = get_str(&ran.summary, "stop_reason");
                    assert_eq!(stop, Some("refusal_free"), "{at}: {:?}", ran.summary);
                    assert!(
                        ran.patch.contains("+#define CALL ::acme::f(1)"),
                        "{at}: {}",
                        ran.patch
                    );
                    assert_eq!(program.values(&ran, &compiler, standard), [Some(7); 2], "{at}");
                    let result = ran.answer("x.cpp").map(|row| get_str(row, "result").unwrap());
                    let expected = (tag == "changed").then_some("equal");
                    assert_eq!(result, expected, "{at}: {:?}", ran.summary);
                }
            }
        }
    }
}

/// How WP-953 runs a program: one judge, and the digest before the compiler.
const FIRST: [&str; 3] = ["--judged-control", "--outcome-digest", "first"];
const ONLY: [&str; 3] = ["--judged-control", "--outcome-digest", "only"];
const CROSS: &str = "--cross-check-compiled";

/// A compiler, with a condition that is true for it and false for the front end.
fn unlike_the_front_end() -> Vec<(Compiler, &'static str)> {
    let gccs = gccs("a branch on a macro of g++").into_iter().map(|gcc| (gcc, "__GNUC__ >= 13"));
    let clang = (clang(), "__has_builtin(__builtin_dump_struct)");
    std::iter::once(clang).chain(gccs).collect()
}

/// The front end does not read `lib.h` for this one.
fn unread(condition: &str) -> String {
    calls("", "dep/any.h", FORMS[0].1).replace("__GNUC__ >= 13", condition)
}

/// The front end reads the same files as the compiler, and another branch.
fn other_branch(condition: &str) -> String {
    format!(
        "#include \"dep/any.h\"\n#include \"lib.h\"\n#if {condition}\n\
         int main() {{ return legacy::f(1); }}\n#else\nint main() {{ return 7; }}\n#endif\n"
    )
}

impl Program<'_> {
    /// A run with `options`, with its list of conflicts if it writes one.
    fn run_listed(&self, compiler: &Compiler, options: &[&str]) -> (Ran, Option<Value>) {
        let at = format!("wp953-unlisted-{}-{}", self.tag, compiler.name);
        let root = test_root(&at);
        let rounds = root.join("rounds");
        let main = root.join("src").join(self.file).display().to_string();
        let options: Vec<_> = options.iter().map(|o| o.replace("READER", &main)).collect();
        let mut options: Vec<_> = options.iter().map(String::as_str).collect();
        options.extend(["--rounds-dir", rounds.to_str().unwrap()]);
        let files = [
            ("lib.h", LIBRARY),
            ("other.h", "#pragma once\n#define CALL 7\n"),
            ("dep/any.h", ANY),
            (self.file, self.text),
        ];
        let (code, said) = run_text(&root, "20", MAIN, "", &files, (&options, "c++20"), |db| {
            compiled_by(db, compiler.path.to_str().unwrap());
        });
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
        let list = fs::read(rounds.join("conflicts.json")).ok();
        let list = list.map(|list| json::parse(&list).unwrap());
        (Ran { at, root, code, said, summary, patch }, list)
    }
}

/// The cross-check refuses `x.cpp`: nothing is published, and nothing says that an
/// option would. `kind` is how the cross-check ends, and `begin` how its words begin.
fn contradicted((ran, list): &(Ran, Option<Value>), (kind, begin): (&str, &str)) {
    let at = &ran.at;
    assert_eq!((ran.code, &*ran.patch), (1, ""), "{at}: {}", ran.said);
    let [item] = rows(list.as_ref().unwrap(), "items") else { panic!("{at}: {list:?}") };
    let what = ["class", "kind"].map(|key| get_str(item, key).unwrap());
    assert_eq!(what, ["proof", kind], "{at}: {item:?}");
    let message = get_str(item, "message").unwrap();
    assert!(message.starts_with(begin), "{at}: {message}");
    let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{at}: {:?}", ran.summary) };
    assert!(get_str(reader, "main").unwrap().ends_with("x.cpp"), "{at}: {reader:?}");
    assert_eq!((get_str(reader, "release"), get_str(reader, "now")), (None, Some("refused")));
    let raw = fs::read_to_string(ran.root.join("summary.json")).unwrap();
    for text in [&raw, &ran.said] {
        assert!(!text.contains("--publish-unconfirmed"), "{at}: {text}");
    }
    assert!(ran.said.contains("the cross-check refuses it, so no option does"), "{}", ran.said);
    assert_eq!(get_u64(&ran.summary, "front_end_reading_only"), Some(0), "{at}");
}

const UNREAD: (&str, &str) = (
    "digest_disagrees",
    "the front end reads no file that the image changes, compiled code differs: the compiler \
     emits something else: ",
);
/// The front end does not know that `main` uses `f`. So it has no new name for the
/// symbol, which is in one text only, and the comparison does not call that a difference.
const EQUAL: (&str, &str) = (
    "cross_check_unanswered",
    "the outcome digest is equal, and the cross-check has no answer: what the compiler emits \
     cannot be compared: the symbol is in one text only",
);

/// A reader is accepted for an equal digest, or because the front end reads no
/// changed file for it. Its compiler takes another branch, and the image is wrong.
/// The cross-check asks it in both modes, and no option publishes the image.
#[test]
fn wp953_the_cross_check_asks_who_reads_another_branch() {
    for (compiler, condition) in unlike_the_front_end() {
        for (tag, text, ends) in
            [("unread", unread(condition), UNREAD), ("branch", other_branch(condition), EQUAL)]
        {
            for (mode, how) in [("first", FIRST), ("only", ONLY)] {
                let tag = format!("{tag}-{mode}-cross");
                let program = Program { tag: &tag, file: "x.cpp", text: &text };
                let options = [&how[..], &[CROSS]].concat();
                contradicted(&program.run_listed(&compiler, &options), ends);
            }
        }
    }
}

/// `--publish-unconfirmed` does not publish what two judges disagree on.
#[test]
fn wp953_no_option_releases_what_the_cross_check_refuses() {
    let (compiler, condition) = unlike_the_front_end().swap_remove(0);
    for (tag, text) in [("unread", unread(condition)), ("branch", other_branch(condition))] {
        for (mode, how) in [("first", FIRST), ("only", ONLY)] {
            let tag = format!("{tag}-{mode}-release");
            let program = Program { tag: &tag, file: "x.cpp", text: &text };
            let options = [&how[..], &[CROSS, "--publish-unconfirmed", "READER"]].concat();
            let (ran, _) = program.run_listed(&compiler, &options);
            assert_eq!((ran.code, &*ran.patch), (1, ""), "{}: {}", ran.at, ran.said);
        }
    }
}

/// The run publishes the wrong image, 7 before and 50 after, and its first line and
/// the summary say how many of the two readers no compiler was asked about.
fn published_on_the_front_ends_reading(program: &Program<'_>, compiler: &Compiler, how: &[&str]) {
    let (ran, list) = program.run_listed(compiler, how);
    assert_eq!((ran.code, list), (0, None), "{}: {}", ran.at, ran.said);
    assert_eq!(program.values(&ran, compiler, "c++20"), [Some(7), Some(50)], "{}", ran.at);
    assert_eq!(get_u64(&ran.summary, "front_end_reading_only"), Some(2), "{}", ran.at);
    let first = ran.said.lines().next().unwrap();
    let label = "; 2 reader(s) accepted on the front end's reading alone; the command's compiler \
                 was not asked";
    let digest = "; decided by the outcome digest: ";
    let before = first.split(digest).next().unwrap();
    assert!(before.ends_with(label), "{}: {first}", ran.at);
}

/// KNOWN WRONG without the cross-check: the front end's reading of a program is not
/// that of its compiler. Here it does not read the file that changes, so `only`
/// accepts the reader on the records' word. `first` asks the compiler, as a run
/// without a digest does, and publishes nothing.
#[test]
fn known_wrong_wp953_front_end_reading_of_a_file_that_only_the_compiler_reads() {
    for (compiler, condition) in unlike_the_front_end() {
        let text = unread(condition);
        let program = |tag| Program { tag, file: "x.cpp", text: &text };
        published_on_the_front_ends_reading(&program("unread-only"), &compiler, &ONLY);
        let (ran, _) = program("unread-first").run_listed(&compiler, &FIRST);
        assert_eq!((ran.code, &*ran.patch), (1, ""), "{}: {}", ran.at, ran.said);
        assert!(ran.said.contains("--publish-unconfirmed="), "{}: {}", ran.at, ran.said);
    }
}

/// KNOWN WRONG for the same reason: the front end reads the file, and another branch
/// of the program. Its digest is equal, and that is enough for both modes.
#[test]
fn known_wrong_wp953_front_end_reading_of_a_branch_that_only_the_compiler_takes() {
    for (compiler, condition) in unlike_the_front_end() {
        let text = other_branch(condition);
        for (tag, how) in [("branch-first", FIRST), ("branch-only", ONLY)] {
            let program = Program { tag, file: "x.cpp", text: &text };
            published_on_the_front_ends_reading(&program, &compiler, &how);
        }
    }
}
