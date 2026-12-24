//! A read-only `acme` has a candidate that is tried and lost. Trying it
//! completes `K<int>`, whose friend defines a function that both images
//! declare. No mode publishes such an image, right or wrong: the finding is
//! that of the friend (`spec/verify.md` §4 step 1b, WP-631). The right ones
//! are lost moves, which WP-711 owns.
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
const FLAG_TEMPLATE: &str = "struct Tag { };
template <class U> constexpr int flag(U);
template <class T> struct K { template <class U> friend constexpr int flag(U) { return 1; } };
";
const TEMPLATE: &str = "template <class> int flag(type-parameter-0-0)";
const RUN: &str =
    "template <class T> int run() { return __builtin_constant_p(flag(T{})) ? 50 : 7; }\n";
const RUNS: &str = "int main() { return run<Tag>(); }\n";
const SEVEN: &str = "int main() { return 7; }\n";

/// The stop of a refused image in each mode.
pub(super) const ENGINE: Mode = ("engine", &["--judged-control"], "rejected");
pub(super) const LADDERS: Mode = ("ladders", &["--site-ladders"], "reader_not_accepted");
pub(super) const ORDINARY: Mode = ("ordinary", &[], "base_verified");
pub(super) type Mode = (&'static str, &'static [&'static str], &'static str);

pub(super) struct Program {
    pub(super) name: &'static str,
    pub(super) dep: String,
    pub(super) main: String,
    /// Another source file of the program, that no run sees.
    pub(super) second: Option<&'static str>,
}

pub(super) fn program(name: &'static str, dep: &str, main: &str) -> Program {
    let (dep, main) = (format!("#pragma once\n{dep}{TOUCH}"), format!("{MOVE}{main}"));
    Program { name, dep, main, second: None }
}

/// The path of [`Program::second`] in `root`, where there is one.
pub(super) fn second(root: &Path) -> Option<PathBuf> {
    Some(root.join("second.cc")).filter(|path| path.exists())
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
    let gccs = gcc("a friend that the move defines").into_iter().chain(old);
    [oracle::oracle().link()].into_iter().chain(gccs.map(|gcc| with_linker(&gcc))).collect()
}

/// The values of `main` with each compiler. GCC answers
/// `__builtin_constant_p` in a function that is no template with `true` only
/// when it optimises.
fn values(root: &Path, standard: &str, main: &Path) -> Vec<i32> {
    let value = |mut compiler: Command| {
        compiler.arg("-O1").args(second(root));
        code_at(standard, root, compiler, main).unwrap()
    };
    compilers().into_iter().map(value).collect()
}

/// The report of `slip verify` on a fresh parse of the sources and on `image`
/// as files.
pub(super) fn verify_report(at: &str, root: &Path, image: &Path) -> Value {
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
    run(&["verify", "-j", "1", "--plan", plan], &paths, 1);
    json::parse(&fs::read(&report).unwrap()).unwrap()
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
    if let Some(text) = p.second {
        fs::write(root.join("second.cc"), text).unwrap();
    }
    (root, summary)
}

/// Each mode and standard that a program is migrated in. The refused image
/// is the same text in every mode, so a right program (`all` false) takes the
/// ladders and the ordinary mode in C++23 alone.
pub(super) fn runs(all: bool) -> impl Iterator<Item = (Mode, &'static str)> {
    [ENGINE, LADDERS, ORDINARY].into_iter().flat_map(move |mode| {
        let first = if all || mode.0 == ENGINE.0 { 0 } else { 2 };
        STANDARDS[first..].iter().map(move |&standard| (mode, standard))
    })
}

/// `p` gives 7 before the move and `after` after it, and every mode refuses
/// the image for the friend `entity`.
fn refused(p: &Program, entity: &str, after: i32) {
    for ((mode, options, _), standard) in runs(after != 7) {
        let at = format!("one-image-{}-{mode}-{standard}", p.name);
        let (root, summary) = migrate(p, &at, standard, options);
        // The publication gate rejects the finding and withdraws the edits.
        let stop = if mode == ENGINE.0 { ENGINE.2 } else { "base_verified" };
        assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{at}");
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        assert!(patch.is_empty(), "{at}: {patch}");
        let text = format!("{summary:?}");
        assert!(text.contains("unaccounted effects/injected-friend"), "{at}: {text}");
        // The evidence of a ladder's blame has the cause and no name.
        let named = text.contains(&format!("{entity}::<injected_friend>"));
        assert!(named || mode == LADDERS.0, "{at}: {text}");
        // The images are the same text in every mode.
        if mode != ENGINE.0 {
            continue;
        }
        let moved = root.join("moved.cpp");
        fs::write(&moved, p.main.replace("legacy", "acme")).unwrap();
        for (main, wanted) in [(root.join("src/m.cpp"), 7), (moved, after)] {
            let values = values(&root, standard, &main);
            assert!(values.iter().all(|&value| value == wanted), "{at}: {values:?}");
        }
    }
}

fn wrong(p: &Program, entity: &str) {
    refused(p, entity, 50);
}

/// Known losses, owner WP-711: the value is 7 with every compiler on both
/// sides.
fn lost_moves(programs: &[(Program, &str)]) {
    for (p, entity) in programs {
        refused(p, entity, 7);
    }
}

/// `p` gives 7 before and after the move, and each mode publishes it.
pub(super) fn right(programs: &[Program]) {
    for p in programs {
        for ((mode, options, _), standard) in runs(false) {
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

/// The class that declares the friend is a member or a base of `K<int>`, or
/// a member of a class with an explicit instantiation declaration.
#[test]
fn a_friend_of_a_member_or_a_base_is_not_published() {
    let base = "template <class T> struct B { friend int probe() { return 1; } };
template <class T> struct K : B<T> { };\n";
    let member = "template <class T> struct K {
  struct I { friend int probe() { return 1; } };
  char c[sizeof(I)];
};\n";
    wrong(&program("base", &format!("{WEAK}{base}"), ADDRESS), "probe()");
    wrong(&program("member-class", &format!("{WEAK}{member}"), ADDRESS), "probe()");
    let outer = "template <class S> struct O {
  template <class T> struct K { friend int probe() { return 1; } };
};
extern template struct O<int>;\n";
    let mut outer = program("extern-outer", &format!("{WEAK}{outer}"), ADDRESS);
    outer.dep = outer.dep.replace("const K<int> &", "const O<int>::K<int> &");
    wrong(&outer, "probe()");
}

/// The candidate goes when `legacy` does, and the definition with it.
#[test]
fn a_definition_that_the_move_takes_away_is_not_published() {
    let lost = |name, dep: &str, main: &str| {
        let mut p = program(name, dep, &main.replace("50 : 7", "7 : 50"));
        p.dep = p.dep.replace("namespace acme {", "namespace acme { }\nnamespace legacy {");
        p
    };
    let run = RUN.replace("50 : 7", "7 : 50");
    wrong(&lost("lost-weak", &format!("{WEAK}{FRIEND}"), ADDRESS), "probe()");
    wrong(&lost("lost-template", &format!("{FLAG_TEMPLATE}{run}"), RUNS), TEMPLATE);
    let hidden = "template <class T> struct K { friend int probe(K) { return 1; } };\n";
    right(&[lost("lost-hidden", hidden, SEVEN)]);
}

/// The definition comes from another class in each image. In `one-asks` no
/// reader sees the body.
#[test]
fn definitions_by_two_instantiations_are_not_published() {
    let of = |name, class: &str, main: &str| {
        let dep = "struct Tag { };
constexpr int flag(Tag);
template <class T> struct K {
  friend constexpr int flag(Tag) { return sizeof(T) == 1 ? 7 : 50; }
};
template <class T> constexpr int ask() { return flag(Tag{}) == 50 ? 1 : 2; }
template <class T> struct H { K<T> k; char c[ask<T>()]; };
namespace legacy { int touch(const K<char> &); }\n";
        let mut p = program(name, dep, main);
        p.dep = p.dep.replace("const K<int> &", &format!("const {class}<long> &"));
        p
    };
    wrong(&of("both-ask", "K", "int main() { return flag(Tag{}); }\n"), "flag(Tag)");
    let size = "int main() { return sizeof(flag(Tag{})) + 3; }\n";
    lost_moves(&[(of("one-asks", "H", size), "flag(Tag)")]);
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
    wrong(&program("template", &format!("{FLAG_TEMPLATE}{RUN}"), RUNS), TEMPLATE);
    // An explicit instantiation declaration is no explicit specialisation.
    let dep = FLAG_TEMPLATE.replace(
        "template <class T> struct",
        "extern template int flag<Tag>(Tag);\ntemplate <class T> struct",
    );
    wrong(&program("template-extern", &format!("{dep}{RUN}"), RUNS), TEMPLATE);
    let dep = "template <class U> [[gnu::weak]] int probe(U);
template <class T> struct K { template <class U> friend int probe(U) { return 1; } };\n";
    let main = "int main() { int (*volatile p)(int) = probe<int>; return p ? 50 : 7; }\n";
    let entity = "template <class> int probe(type-parameter-0-0)";
    wrong(&program("template-weak", dep, main), entity);
}

/// The declarations around the move: `K<int>` is completed after it only.
#[test]
fn right_programs_that_do_not_see_the_definition_are_lost_moves() {
    let weak = format!("{WEAK}{FRIEND}");
    let size = "int main() { return sizeof(flag(Tag{})) + 3; }\n";
    let dead = "int main() { if (x == 99) return sizeof(flag(Tag{})); return 7; }\n";
    lost_moves(&[
        (program("unused-weak", &weak, SEVEN), "probe()"),
        (program("unused-flag", FLAG, SEVEN), "flag(Tag)"),
        (program("unused-template", FLAG_TEMPLATE, SEVEN), TEMPLATE),
        (program("sizeof", FLAG, size), "flag(Tag)"),
        (program("called-dead", FLAG, dead), "flag(Tag)"),
        (program("address-ignored", &weak, &ADDRESS.replace("50 : 7", "7 : 7")), "probe()"),
    ]);
}

/// Both images define the function: by the definition of `K<int>`, or
/// through `K<char>`, and then one image asks for the body.
#[test]
fn right_programs_with_the_definition_in_both_images_are_lost_moves() {
    let explicit = |name, dep: &str, main: &str| {
        let mut p = program(name, dep, main);
        p.dep.push_str("template struct K<int>;\n");
        p
    };
    let asked = |name, dep: &str, ask: &str, main: &str| {
        let asks = format!(
            "constexpr int z = sizeof(K<char>);
template <class T> constexpr int ask() {{ {ask} }}
template <class T> struct H {{ char c[__builtin_constant_p(ask<T>()) ? 1 : 2]; }};\n"
        );
        let mut p = program(name, &format!("{dep}{asks}"), main);
        p.dep = p.dep.replace("const K<int> &", "const H<int> &");
        p
    };
    let weak = format!("{WEAK}{FRIEND}");
    let body = "return flag(Tag{});";
    let size = "int main() { return sizeof(flag(Tag{})) + 3; }\n";
    let defined = "extern \"C\" int probe();
template <class T> struct K { friend int probe() { return 7; } };\n";
    lost_moves(&[
        (explicit("both", &weak, &ADDRESS.replace("50 : 7", "7 : 50")), "probe()"),
        (explicit("both-called", defined, "int main() { return probe(); }\n"), "probe()"),
        (
            asked(
                "both-weak",
                &weak,
                "int (*q)() = probe; return q == nullptr ? 2 : 1;",
                "int main() { return sizeof(probe()) + 3; }\n",
            ),
            "probe()",
        ),
        (asked("both-flag", FLAG, body, size), "flag(Tag)"),
        (asked("both-template", FLAG_TEMPLATE, body, size), TEMPLATE),
    ]);
}

#[test]
fn right_programs_with_a_hidden_friend_are_published() {
    let hidden = "template <class T> struct K { friend constexpr int probe(K) { return 1; } };\n";
    let asked = |name, what: &str| {
        let class = format!("{hidden}template <class T> struct H {{ char c[{what}]; }};\n");
        let mut p = program(name, &class, SEVEN);
        p.dep = p.dep.replace("const K<int> &", "const H<int> &");
        p
    };
    right(&[
        program("hidden", hidden, SEVEN),
        asked("hidden-sizeof", "sizeof(probe(K<T>()))"),
        asked("hidden-called", "probe(K<T>())"),
    ]);
}

/// `probe` is defined in both images, and only the lost candidate asks for
/// it, in a constant expression. No compiler emits it for that, so the weak
/// declaration of the second file stays null.
#[test]
fn a_right_program_with_a_body_asked_for_in_one_image_is_published() {
    let dep = "extern \"C\" inline int probe() { return 1; }
template <class T> int (*z)() = probe;
template <class T> struct K { char c[sizeof(z<T>)]; };
int value();\n";
    let mut p = program("second-unit", dep, "int main() { return value(); }\n");
    p.second = Some(
        "extern \"C\" [[gnu::weak]] int probe();
int value() { int (*volatile p)() = probe; return p ? 50 : 7; }\n",
    );
    right(&[p]);
}
