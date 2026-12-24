//! A read-only `acme` has a candidate that is tried and lost. Trying it
//! completes `K<int>`, whose friend defines a function that both images
//! declare and use (`spec/verify.md` §4 step 3 "Defined in one image only",
//! WP-696). The engine and the ladders refuse the image. The ordinary mode
//! verifies through the publication gate, which rejects only direct findings
//! and failed parses; a derived finding does not stop it. It publishes these
//! programs, and `slip verify` refuses its image.
use super::built::{gcc, with_linker};
use super::wp438_judge::run_with_standard;
use super::wp584_compilers::{code_at, published};
use super::*;
use std::io::Write as _;
use std::process::Command;

pub(super) const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
/// The candidate, and the call that tries it.
const TOUCH: &str = "int touch(...);\nnamespace acme { int touch(const K<int> &); }\n";
const MOVE: &str = "#include \"dep/dep.h\"
namespace legacy { struct E { int v; }; }
constexpr int x = sizeof(touch(legacy::E{}));
";
const WEAK: &str = "extern \"C\" [[gnu::weak]] int probe();\n";
const FRIEND: &str = "template <class T> struct K { friend int probe() { return 1; } };\n";
const ADDRESS: &str = "int main() { int (*volatile p)() = probe; return p ? 50 : 7; }\n";
const FLAG: &str = "struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
";
const RUN: &str =
    "template <class T> int run() { return __builtin_constant_p(flag(T{})) ? 50 : 7; }\n";
const RUNS: &str = "int main() { return run<Tag>(); }\n";
const SEVEN: &str = "int main() { return 7; }\n";

/// The stop of a refused image in each mode; `None` where the mode publishes
/// it.
pub(super) const ENGINE: Mode = ("engine", &["--judged-control"], Some("rejected"));
pub(super) const LADDERS: Mode = ("ladders", &["--site-ladders"], Some("reader_not_accepted"));
pub(super) const ORDINARY: Mode = ("ordinary", &[], None);
pub(super) type Mode = (&'static str, &'static [&'static str], Option<&'static str>);

pub(super) struct Program {
    pub(super) name: &'static str,
    pub(super) dep: String,
    pub(super) main: String,
}

pub(super) fn program(name: &'static str, dep: &str, main: &str) -> Program {
    Program { name, dep: format!("#pragma once\n{dep}{TOUCH}"), main: format!("{MOVE}{main}") }
}

/// Clang 19, GCC 14, and GCC 13 where the machine has it. With
/// `SLIP_REQUIRE_ALL=1` a missing GCC 14 is a failure; otherwise the test says
/// on stderr which GCC it leaves out.
pub(super) fn compilers() -> Vec<Command> {
    let old = oracle::find_subject(&["g++-13"]);
    if old.is_none() {
        let said = "\n*** SKIPPED: WP-696, the GCC 13 part. No g++-13 on PATH. ***\n";
        std::io::stderr().write_all(said.as_bytes()).unwrap();
    }
    let gccs = gcc("a definition in one image only").into_iter().chain(old);
    [oracle::oracle().link()].into_iter().chain(gccs.map(|gcc| with_linker(&gcc))).collect()
}

/// The values of `main` with each compiler. GCC answers
/// `__builtin_constant_p` in a function that is no template with `true` only
/// when it optimises.
fn values(root: &Path, standard: &str, main: &Path) -> Vec<i32> {
    let value = |mut compiler: Command| {
        compiler.arg("-O1");
        code_at(standard, root, compiler, main).unwrap()
    };
    compilers().into_iter().map(value).collect()
}

/// `slip verify` on a fresh parse of the sources and on `image` as files:
/// its text, and its report.
pub(super) fn verify_report(at: &str, root: &Path, image: &Path) -> (String, Value) {
    let (src, post, store) = (root.join("src"), root.join("post"), root.join("verify-store"));
    fs::create_dir_all(post.join("dep")).unwrap();
    fs::copy(image, post.join("m.cpp")).unwrap();
    fs::copy(src.join("dep/dep.h"), post.join("dep/dep.h")).unwrap();
    let (cdb, dep) = (src.join("compile_commands.json"), src.join("dep"));
    let (declared, report) = (root.join("declared.decl"), root.join("verify.json"));
    let run = |command: &[&str], paths: &[(&str, &Path)], wanted: i32| {
        let mut args = os(command);
        for &(flag, path) in paths {
            args.extend([flag.into(), path.into()]);
        }
        let (code, out, err) = run_slip_env(&args, None);
        assert_eq!(code, wanted, "{at}: {out}\n{err}");
        out
    };
    let sources: [(&str, &Path); 4] =
        [("--db", &cdb), ("--store", &store), ("--owned", &src), ("--readonly", &dep)];
    let out = run(&["parse", "-j", "1"], &sources, 0);
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim();
    let paths: [(&str, &Path); 5] = [
        ("--store", &store),
        ("--declared", &declared),
        ("--root", &src),
        ("--post", &post),
        ("--report", &report),
    ];
    let text = run(&["verify", "-j", "1", "--plan", plan], &paths, 1);
    (text, json::parse(&fs::read(&report).unwrap()).unwrap())
}

/// Migrates `p` in one mode, and gives the summary and the published image.
pub(super) fn migrate(
    p: &Program,
    at: &str,
    standard: &str,
    options: &[&str],
) -> (case_scratch::Scratch, Value) {
    let root = test_root(at);
    let declared = root.join("declared.decl");
    let mut options = options.to_vec();
    options.extend(["--declared", declared.to_str().unwrap()]);
    let dep = [("dep/dep.h", p.dep.as_str())];
    let summary = run_with_standard(&root, "40", &p.main, "", &dep, &options, standard);
    (root, summary)
}

/// `p` gives 7 before the move and 50 after it. `entity` is the function
/// that `K<int>` defines after the move only.
fn wrong(p: &Program, entity: &str) {
    for (mode, options, stop) in [ENGINE, LADDERS, ORDINARY] {
        for standard in STANDARDS {
            let at = format!("one-image-{}-{mode}-{standard}", p.name);
            let (root, summary) = migrate(p, &at, standard, options);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            let image = if let Some(stop) = stop {
                assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{at}");
                assert!(patch.is_empty(), "{at}: {patch}");
                let moved = root.join("moved.cpp");
                fs::write(&moved, p.main.replace("legacy", "acme")).unwrap();
                moved
            } else {
                assert!(!patch.is_empty(), "{at}");
                let image = published(&root);
                let (text, report) = verify_report(&at, &root, &image);
                assert_eq!(get_str(&report, "verdict"), Some("not_verified"), "{at}");
                let findings = get_field(&report, "findings").unwrap();
                let Some(Value::Array(groups)) = get_field(findings, "groups") else {
                    panic!("{at}: {findings:?}")
                };
                let [group] = groups.as_slice() else { panic!("{at}: {groups:?}") };
                assert_eq!(get_str(group, "kind"), Some("derived_only_post"), "{at}");
                let name = format!("{entity}::<definition>");
                assert_eq!(get_str(group, "name"), Some(&*name), "{at}");
                let says = format!(
                    "  says `{entity}` is now defined by the instantiation of `K<int>` in this \
                     translation unit; it was only declared before"
                );
                assert!(text.lines().any(|line| line == says), "{at}: {text}");
                image
            };
            let before = values(&root, standard, &root.join("src/m.cpp"));
            assert!(before.iter().all(|&value| value == 7), "{at}: {before:?}");
            let after = values(&root, standard, &image);
            assert!(after.iter().all(|&value| value == 50), "{at}: {after:?}");
        }
    }
}

/// `p` gives 7 before and after the move, and each mode publishes it.
pub(super) fn right(programs: &[Program]) {
    for p in programs {
        for (mode, options, _) in [ENGINE, LADDERS, ORDINARY] {
            // The published image is the same text in every mode.
            let standards = if mode == "engine" { &STANDARDS[..] } else { &STANDARDS[2..] };
            for standard in standards {
                let at = format!("one-image-{}-{mode}-{standard}", p.name);
                let (root, summary) = migrate(p, &at, standard, options);
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}");
                for main in [root.join("src/m.cpp"), published(&root)] {
                    let values = values(&root, standard, &main);
                    assert!(values.iter().all(|&value| value == 7), "{at}: {values:?}");
                }
            }
        }
    }
}

#[test]
fn a_weak_function_that_the_move_defines_is_not_published() {
    wrong(&program("weak", &format!("{WEAK}{FRIEND}"), ADDRESS), "probe()");
}

#[test]
fn a_constexpr_function_that_the_move_defines_is_not_published() {
    wrong(&program("flag", &format!("{FLAG}{RUN}"), RUNS), "flag(Tag)");
}

#[test]
fn a_reader_in_an_inline_function_is_not_published() {
    let main = "inline int run() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }
int main() { return run(); }\n";
    wrong(&program("inline", FLAG, main), "flag(Tag)");
}

#[test]
fn a_function_declared_in_a_block_is_not_published() {
    let main = "int main() {
  extern int probe() __attribute__((weak));
  int (*volatile p)() = probe;
  return p ? 50 : 7;
}\n";
    wrong(&program("block-extern", FRIEND, main), "probe()");
}

#[test]
fn a_friend_of_a_plain_class_is_not_published() {
    let dep = FLAG.replace(
        "struct Tag { };\nconstexpr int flag(Tag);",
        "struct Tag { friend constexpr int flag(Tag); };",
    );
    wrong(&program("plain-class", &format!("{dep}{RUN}"), RUNS), "flag(Tag)");
}

#[test]
fn a_friend_template_that_the_move_defines_is_not_published() {
    let dep = "struct Tag { };
template <class U> constexpr int flag(U);
template <class T> struct K { template <class U> friend constexpr int flag(U) { return 1; } };
";
    wrong(&program("template", &format!("{dep}{RUN}"), RUNS), "flag<Tag>(Tag)");
}

#[test]
fn right_programs_with_an_unused_definition_are_published() {
    right(&[
        program("unused-weak", &format!("{WEAK}{FRIEND}"), SEVEN),
        program("unused-flag", FLAG, SEVEN),
        program("sizeof", FLAG, "int main() { return sizeof(flag(Tag{})) + 3; }\n"),
    ]);
}

#[test]
fn right_programs_with_a_hidden_friend_are_published() {
    let hidden = "template <class T> struct K { friend constexpr int probe(K) { return 1; } };\n";
    right(&[program("hidden", hidden, SEVEN)]);
}

/// Both images define the function through `K<char>`. One asks for the body.
#[test]
fn right_programs_with_the_definition_in_both_images_are_published() {
    let both = |name, dep: &str, ask: &str, main: &str| {
        let asks = format!(
            "constexpr int z = sizeof(K<char>);
template <class T> constexpr int ask() {{ {ask} }}
template <class T> struct H {{ char c[__builtin_constant_p(ask<T>()) ? 1 : 2]; }};\n"
        );
        let mut p = program(name, &format!("{dep}{asks}"), main);
        p.dep = p.dep.replace("const K<int> &", "const H<int> &");
        p
    };
    right(&[
        both(
            "both-weak",
            &format!("{WEAK}{FRIEND}"),
            "int (*q)() = probe; return q == nullptr ? 2 : 1;",
            "int main() { return sizeof(probe()) + 3; }\n",
        ),
        both(
            "both-flag",
            FLAG,
            "return flag(Tag{});",
            "int main() { return sizeof(flag(Tag{})) + 3; }\n",
        ),
    ]);
}
