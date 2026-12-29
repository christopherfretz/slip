//! A command whose compiler reads a file that the front end does not read for
//! it (`spec/landed/migrate/WP-713.md` §1). Here a branch on a macro of g++
//! leads to it. No edit reaches such a command by the front end's list, and
//! verify has nothing to refuse; the comparison asks the compiler.

use super::emitted_images::{Compiler, compiled_by, gccs};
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
        let closed = self.file.starts_with("dep/").then_some("--closed-world");
        let option = option(&root);
        let mode = Some(mode).filter(|m| !m.is_empty());
        let options: Vec<_> = mode.into_iter().chain(closed).chain(option.as_deref()).collect();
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

/// Probe: a reader whose front end reads no changed file while its compiler
/// does is asked by someone, also with `only`.
#[test]
fn zz_wp953_a_reader_that_only_the_compiler_takes_to_the_change_is_asked() {
    let unread = calls("", "dep/any.h", FORMS[0].1);
    for (mode, options) in [
        ("only", &["--judged-control", "--outcome-digest", "only"][..]),
        ("cross", &["--judged-control", "--outcome-digest", "only", "--cross-check-compiled"]),
    ] {
        for compiler in gccs("zz").into_iter().take(1) {
            zz_is_not_published(&format!("unread-{mode}"), &unread, &compiler, options);
        }
    }
}

/// Probe: a branch that only the compiler takes, in files that the front end
/// reads, is not published on the digest's word.
#[test]
fn zz_wp953_a_branch_that_only_the_compiler_takes_is_not_published() {
    let both = "#include \"dep/any.h\"\n#include \"lib.h\"\n#if __GNUC__ >= 13\n\
                int main() { return legacy::f(1); }\n#else\nint main() { return 7; }\n#endif\n";
    for (mode, options) in [
        ("first", &["--judged-control", "--outcome-digest", "first"][..]),
        ("only", &["--judged-control", "--outcome-digest", "only"]),
    ] {
        for compiler in gccs("zz").into_iter().take(1) {
            zz_is_not_published(&format!("both-{mode}"), both, &compiler, options);
        }
    }
}

/// Probe: a disagreement of `--cross-check-compiled` names no option that would
/// publish, as none does.
#[test]
fn zz_wp953_a_disagreement_offers_no_release() {
    let both = "#include \"dep/any.h\"\n#include \"lib.h\"\n#if __GNUC__ >= 13\n\
                int main() { return legacy::f(1); }\n#else\nint main() { return 7; }\n#endif\n";
    let options: &[&str] =
        &["--judged-control", "--outcome-digest", "first", "--cross-check-compiled"];
    for compiler in gccs("zz").into_iter().take(1) {
        let (code, said, root) = zz_run("release", both, &compiler, options);
        assert_eq!(code, 1, "{said}");
        let summary = fs::read_to_string(root.join("summary.json")).unwrap();
        assert!(!said.contains("--publish-unconfirmed"), "{said}");
        assert!(!summary.contains("--publish-unconfirmed"), "{summary}");
    }
}

/// Probe: without `--closed-world`, `only` says that this is why a reader that
/// verify cannot decide is refused, and not that an equal digest is unknown.
#[test]
fn zz_wp953_only_names_the_closed_world() {
    let undecided = "static_assert([] { return 4; }() == 4);\n\
                     namespace legacy { inline int g() { return 7; } }\n\
                     int main() { return legacy::g() - 7; }\n";
    let options: &[&str] = &["--judged-control", "--outcome-digest", "only"];
    for compiler in gccs("zz").into_iter().take(1) {
        let (code, said, _root) = zz_run("closed", undecided, &compiler, options);
        assert_eq!(code, 1, "{said}");
        assert!(said.contains("closed world"), "{said}");
    }
}

fn zz_run(
    tag: &str,
    text: &str,
    compiler: &Compiler,
    options: &[&str],
) -> (i32, String, case_scratch::Scratch) {
    let root = test_root(&format!("wp953-zz-{tag}-{}", compiler.name));
    let files = [
        ("lib.h", LIBRARY),
        ("other.h", "#pragma once\n#define CALL 7\n"),
        ("dep/any.h", ANY),
        ("x.cpp", text),
    ];
    let (code, said) = run_text(&root, "20", MAIN, "", &files, (options, "c++20"), |db| {
        compiled_by(db, compiler.path.to_str().unwrap());
    });
    (code, said, root)
}

fn zz_is_not_published(tag: &str, text: &str, compiler: &Compiler, options: &[&str]) {
    let (code, said, root) = zz_run(tag, text, compiler, options);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    assert_eq!(patch, "", "{tag}: code {code}\n{said}");
}

/// Probe: a reader that the digest refuses is in an item of its kind, also
/// where verify has rows of its own that it cannot decide.
#[test]
fn zz_wp953_a_reader_that_the_digest_refuses_has_a_digest_item() {
    let source = "#include \"dep/x.h\"\n\
        namespace legacy { template <class T> int h() { return sizeof(char[1u <= T(1) ? 1 : 2]); } }\n\
        namespace legacy { template<class T> constexpr bool operator<=(unsigned, T) { return false; } }\n\
        int main() { return legacy::h<acme::X>() - 1; }\n";
    let header = "#pragma once\nnamespace acme { struct X { constexpr explicit X(unsigned) {} };\n\
        constexpr bool operator<=(long, X) { return true; } }\n";
    let root = test_root("wp953-zz-digest-item");
    let options: &[&str] = &["--judged-control", "--closed-world", "--outcome-digest", "only"];
    let (code, said) =
        run_text(&root, "20", source, "stay legacy::h\n", &[("dep/x.h", header)], (options, "c++20"), |_| {});
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("the outcome digest is different"), "{said}");
    let summary = fs::read_to_string(root.join("summary.json")).unwrap();
    assert!(summary.contains("\"kind\": \"digest_different\""), "{summary}");
}
