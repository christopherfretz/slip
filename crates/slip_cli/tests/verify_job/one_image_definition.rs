//! A function that both images declare, and that an instantiation defines in
//! one of them (`spec/verify.md` §4 step 3 "Defined in one image only",
//! WP-696). `legacy` moves to `acme`, where a read-only candidate is tried
//! and lost. Trying it completes `K<int>`, whose friend defines the function.
//!
//! Each program is built and run before and after the move with the compilers
//! of the machine, in C++17, C++20 and C++23. A wrong form gives 50 where it
//! gave 7. A right twin gives 7 on both sides.
use std::io::Write as _;
use std::path::Path;
use std::process::Command;

use super::{
    Digest, FindingKind, Shard, Status, Tree, VerdictKind, counter, declared_of, kind, oracle,
    proc, rename_ns, write,
};

pub(super) const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
/// The candidate that is lost, and the call that tries it.
const TOUCH: &str = "int touch(...);\nnamespace acme { int touch(const K<int> &); }\n";
const MOVE: &str = "namespace legacy { struct E { int v; }; }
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
const RUN: &str =
    "template <class T> int run() { return __builtin_constant_p(flag(T{})) ? 50 : 7; }\n";
const RUNS: &str = "int main() { return run<Tag>(); }\n";
const SEVEN: &str = "int main() { return 7; }\n";

/// The value of `main` before and after the move.
pub(super) type Values = [i32; 2];
pub(super) const WRONG: Values = [7, 50];
pub(super) const RIGHT: Values = [7, 7];

pub(super) struct Program {
    pub(super) name: &'static str,
    pub(super) dep: String,
    pre: String,
    post: String,
}

/// A program whose `main.cpp` holds `source`, and after the move the same
/// with `acme` for `legacy`.
fn images(name: &'static str, dep: &str, pre: &str, post: &str) -> Program {
    let main = |text: &str| format!("#include \"d.h\"\n{text}");
    Program { name, dep: format!("#pragma once\n{dep}"), pre: main(pre), post: main(post) }
}

/// The usual form: `dep` and the lost candidate, the move, and `main`.
pub(super) fn program(name: &'static str, dep: &str, main: &str) -> Program {
    candidate(name, dep, "", main)
}

/// As [`program`]; `after` follows the candidate in the header.
fn candidate(name: &'static str, dep: &str, after: &str, main: &str) -> Program {
    let pre = format!("{MOVE}{main}");
    images(name, &format!("{dep}{TOUCH}{after}"), &pre, &pre.replace("legacy", "acme"))
}

/// The compilers: the Clang oracle, GCC 14 and GCC 13. With
/// `SLIP_REQUIRE_ALL=1` a missing GCC 14 is a failure; GCC 13 runs where the
/// machine has it. A GCC that is left out is `None`, and named on stderr.
fn compilers() -> [Option<Command>; 3] {
    let gcc = |version: &str, names: &[&str]| {
        let found = oracle::find_subject(names).filter(|gcc| {
            let out = gcc.command().arg("-dumpversion").output().unwrap();
            String::from_utf8_lossy(&out.stdout).trim().split('.').next() == Some(version)
        });
        let found = found.map(|gcc| {
            let mut command = gcc.command();
            command.env("PATH", std::env::var_os("PATH").unwrap());
            command
        });
        if found.is_none() {
            let said = format!("\n*** SKIPPED: WP-696, the GCC {version} part. Not on PATH. ***\n");
            std::io::stderr().write_all(said.as_bytes()).unwrap();
        }
        found
    };
    let new = gcc("14", &["g++-14", "g++"]);
    let gate = std::env::var_os("SLIP_REQUIRE_ALL").is_some_and(|v| v == "1");
    assert!(new.is_some() || !gate, "no g++ 14 on PATH (SLIP_REQUIRE_ALL=1)");
    [Some(oracle::oracle().link()), new, gcc("13", &["g++-13"])]
}

/// The exit code. GCC answers `__builtin_constant_p` in a function that is no
/// template with `true` only when it optimises.
fn value(mut compiler: Command, standard: &str, dir: &Path, second: Option<&Path>) -> i32 {
    let exe = dir.join("prog");
    compiler.arg(format!("-std={standard}")).args(["-O1", "-w", "-I"]).arg(dir);
    let out = compiler.arg(dir.join("a.cpp")).args(second).arg("-o").arg(&exe).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    proc::program(&exe).status().unwrap().code().unwrap()
}

/// Verifies the move of `p` after a check of its values: `clang`, and `gcc`
/// for both versions of GCC.
pub(super) fn verify(p: &Program, standard: &str, clang: Values, gcc: Values) -> Shard {
    verify_with(p, standard, clang, gcc, None)
}

/// As [`verify`]; `second` is another source file of the program.
fn verify_with(
    p: &Program,
    standard: &str,
    clang: Values,
    gcc: Values,
    second: Option<&str>,
) -> Shard {
    let at = format!("{} {standard}", p.name);
    let tree = Tree::new(
        &format!("one-image-{}-{standard}", p.name),
        &[("d.h", &p.dep), ("a.cpp", &p.pre)],
    );
    write(&tree.post.join("d.h"), &p.dep);
    write(&tree.post.join("a.cpp"), &p.post);
    let second = second.map(|text| {
        let path = tree.post.join("second.cc");
        write(&path, text);
        path
    });
    for (i, dir) in [&tree.subject, &tree.post].into_iter().enumerate() {
        for (compiler, wanted) in compilers().into_iter().zip([clang, gcc, gcc]) {
            if let Some(compiler) = compiler {
                let name = compiler.get_program().display().to_string();
                assert_eq!(
                    value(compiler, standard, dir, second.as_deref()),
                    wanted[i],
                    "{at}: {name}, image {i}"
                );
            }
        }
    }
    let o = tree.observer_of("a.cpp", &[&format!("-std={standard}")]);
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{at}: {:?}", m.outcome);
    let declared = declared_of(&tree, rename_ns("acme", "legacy"), &["d.h"]);
    let v = tree.verify_with(&o, &tree.params(declared)).unwrap();
    assert_eq!(v.outcome.status, Status::Ok, "{at}: {:?}", v.outcome);
    v
}

/// The only finding of `v` is `entity`'s definition in one image, made by
/// instantiating `class`.
fn found(at: &str, v: &Shard, side: FindingKind, entity: &str, class: &str) -> Digest {
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "{at}: {verdict:?}");
    // R1: no tier waives it.
    assert!(v.by_outcome.is_none(), "{at}");
    let [f] = verdict.findings.as_slice() else { panic!("{at}: {verdict:?}") };
    assert_eq!((f.kind, f.name.as_str()), (side, &*format!("{entity}::<definition>")), "{at}");
    let w = f.location.as_ref().unwrap();
    let what = if side == FindingKind::DerivedOnlyPre { &w.pre.what } else { &w.post.what };
    assert_eq!(*what, format!("defined by the instantiation of `{class}`"), "{at}");
    let blame = v.blame.as_ref().unwrap();
    assert_eq!(blame.names, ["definition_in_one_image"], "{at}");
    f.key.unwrap()
}

/// Each program, with its value for Clang and for GCC, and the function
/// whose definition is found with the class that made it.
type Wrong = (Program, Values, Values, &'static str, &'static str);

fn wrong(programs: &[Wrong]) {
    for standard in STANDARDS {
        for (p, clang, gcc, entity, class) in programs {
            let at = format!("{} {standard}", p.name);
            let v = verify(p, standard, *clang, *gcc);
            found(&at, &v, FindingKind::DerivedOnlyPost, entity, class);
        }
    }
}

fn right(programs: &[Program]) {
    for standard in STANDARDS {
        for p in programs {
            let v = verify(p, standard, RIGHT, RIGHT);
            assert_eq!(kind(&v), VerdictKind::Verified, "{} {standard}: {:?}", p.name, v.verdict);
        }
    }
}

#[test]
fn a_friend_defined_in_the_post_image_only_is_found() {
    wrong(&[
        (program("weak", &format!("{WEAK}{FRIEND}"), ADDRESS), WRONG, WRONG, "probe()", "K<int>"),
        (program("flag", &format!("{FLAG}{RUN}"), RUNS), WRONG, WRONG, "flag(Tag)", "K<int>"),
        (
            program(
                "inline",
                FLAG,
                "inline int run() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }
int main() { return run(); }\n",
            ),
            WRONG,
            WRONG,
            "flag(Tag)",
            "K<int>",
        ),
    ]);
}

#[test]
fn a_friend_template_defined_in_the_post_image_only_is_found() {
    let weak = "template <class U> [[gnu::weak]] int probe(U);
template <class T> struct K { template <class U> friend int probe(U) { return 1; } };\n";
    let explicit = FLAG_TEMPLATE.replace(
        "template <class T> struct",
        "extern template int flag<Tag>(Tag);\ntemplate <class T> struct",
    );
    wrong(&[
        (
            program("template", &format!("{FLAG_TEMPLATE}{RUN}"), RUNS),
            WRONG,
            WRONG,
            "flag<Tag>(Tag)",
            "K<int>",
        ),
        (
            program(
                "template-weak",
                weak,
                "int main() { int (*volatile p)(int) = probe<int>; return p ? 50 : 7; }\n",
            ),
            WRONG,
            WRONG,
            "probe<int>(int)",
            "K<int>",
        ),
        // An explicit instantiation declaration is no explicit specialisation.
        (
            program("template-extern", &format!("{explicit}{RUN}"), RUNS),
            WRONG,
            WRONG,
            "flag<Tag>(Tag)",
            "K<int>",
        ),
    ]);
}

/// The function's other declaration is not at namespace scope, or not `K`
/// itself has the friend.
#[test]
fn every_place_of_the_other_declaration_and_of_the_friend_is_read() {
    let base = "template <class T> struct B { friend int probe() { return 1; } };
template <class T> struct K : B<T> { };\n";
    let member = "template <class T> struct K {
  struct I { friend int probe() { return 1; } };
  char c[sizeof(I)];
};\n";
    let outer = format!(
        "{WEAK}template <class S> struct O {{
  template <class T> struct K {{ friend int probe() {{ return 1; }} }};
}};
extern template struct O<int>;
int touch(...);
namespace acme {{ int touch(const O<int>::K<int> &); }}\n"
    );
    let moved = format!("{MOVE}{ADDRESS}");
    let block = "int main() {
  extern int probe() __attribute__((weak));
  int (*volatile p)() = probe;
  return p ? 50 : 7;
}\n";
    let plain = FLAG.replace(
        "struct Tag { };\nconstexpr int flag(Tag);",
        "struct Tag { friend constexpr int flag(Tag); };",
    );
    wrong(&[
        (program("block-extern", FRIEND, block), WRONG, WRONG, "probe()", "K<int>"),
        (
            program("plain-class", &format!("{plain}{RUN}"), RUNS),
            WRONG,
            WRONG,
            "flag(Tag)",
            "K<int>",
        ),
        (
            program("member-class", &format!("{WEAK}{member}"), ADDRESS),
            WRONG,
            WRONG,
            "probe()",
            "K<int>::I",
        ),
        (program("base", &format!("{WEAK}{base}"), ADDRESS), WRONG, WRONG, "probe()", "B<int>"),
        (
            images("extern-outer", &outer, &moved, &moved.replace("legacy", "acme")),
            WRONG,
            WRONG,
            "probe()",
            "O<int>::K<int>",
        ),
    ]);
}

/// The candidate goes when `legacy` does, and the definition with it.
#[test]
fn a_definition_that_only_the_pre_image_has_is_found() {
    let touch = TOUCH.replace("acme", "legacy") + "namespace acme { }\n";
    let lost = |name, dep: &str, main: &str| {
        let pre = format!("{MOVE}{main}").replace("50 : 7", "7 : 50");
        images(name, &format!("{dep}{touch}"), &pre, &pre.replace("legacy", "acme"))
    };
    let run = RUN.replace("50 : 7", "7 : 50");
    let programs = [
        (lost("lost-weak", &format!("{WEAK}{FRIEND}"), ADDRESS), "probe()"),
        (lost("lost-template", &format!("{FLAG_TEMPLATE}{run}"), RUNS), "flag<Tag>(Tag)"),
    ];
    for standard in STANDARDS {
        for (p, entity) in &programs {
            let v = verify(p, standard, WRONG, WRONG);
            found(p.name, &v, FindingKind::DerivedOnlyPre, entity, "K<int>");
        }
        let hidden = "template <class T> struct K { friend int probe(K) { return 1; } };\n";
        let v = verify(&lost("lost-hidden", hidden, SEVEN), standard, RIGHT, RIGHT);
        assert_eq!(kind(&v), VerdictKind::Verified, "{standard}: {:?}", v.verdict);
    }
}

/// The body is asked for by nothing, or the class alone declares the friend.
#[test]
fn a_definition_that_nothing_sees_is_accepted() {
    let hidden = "template <class T> struct K { friend constexpr int probe(K) { return 1; } };\n";
    let asked = |what: &str| {
        let touch = TOUCH.replace('K', "H");
        let dep = format!("{hidden}template <class T> struct H {{ char c[{what}]; }};\n{touch}");
        format!("{dep}{MOVE}")
    };
    let hidden_asked = |name, what: &str| {
        let text = asked(what);
        let (dep, moved) = text.split_once("namespace legacy").unwrap();
        let pre = format!("namespace legacy{moved}{SEVEN}");
        images(name, dep, &pre, &pre.replace("legacy", "acme"))
    };
    right(&[
        program("unused-weak", &format!("{WEAK}{FRIEND}"), SEVEN),
        program("unused-flag", FLAG, SEVEN),
        program("unused-template", FLAG_TEMPLATE, SEVEN),
        program("sizeof", FLAG, "int main() { return sizeof(flag(Tag{})) + 3; }\n"),
        program("hidden", hidden, SEVEN),
        hidden_asked("hidden-sizeof", "sizeof(probe(K<T>()))"),
        hidden_asked("hidden-called", "probe(K<T>())"),
    ]);
}

/// Both images have the definition through `K<char>`, and the body is asked
/// for in one. A rule on the unit `definition` alone would refuse these.
#[test]
fn a_definition_that_both_images_have_is_accepted() {
    let asks = |name, dep: &str, ask: &str, main: &str| {
        let text = format!(
            "{dep}constexpr int z = sizeof(K<char>);
template <class T> constexpr int ask() {{ {ask} }}
template <class T> struct H {{ char c[__builtin_constant_p(ask<T>()) ? 1 : 2]; }};
{}",
            TOUCH.replace('K', "H")
        );
        let pre = format!("{MOVE}{main}");
        images(name, &text, &pre, &pre.replace("legacy", "acme"))
    };
    let flag = "return flag(Tag{});";
    let size = "int main() { return sizeof(flag(Tag{})) + 3; }\n";
    right(&[
        asks(
            "both-weak",
            &format!("{WEAK}{FRIEND}"),
            "int (*q)() = probe; return q == nullptr ? 2 : 1;",
            "int main() { return sizeof(probe()) + 3; }\n",
        ),
        asks("both-flag", FLAG, flag, size),
        asks("both-template", FLAG_TEMPLATE, flag, size),
        // An explicit instantiation definition defines in both images.
        candidate(
            "both-explicit",
            &format!("{WEAK}{FRIEND}"),
            "template struct K<int>;\n",
            &ADDRESS.replace("50 : 7", "7 : 50"),
        ),
    ]);
}

/// The definition comes from another class in each image. When one image asks
/// for it, nothing differs; when both do, the two bodies are compared.
#[test]
fn definitions_by_two_instantiations_are_told_apart_when_both_are_asked_for() {
    let dep = |touch: &str| {
        format!(
            "struct Tag {{ }};
constexpr int flag(Tag);
template <class T> struct K {{
  friend constexpr int flag(Tag) {{ return sizeof(T) == 1 ? 7 : 50; }}
}};
template <class T> constexpr int ask() {{ return flag(Tag{{}}) == 50 ? 1 : 2; }}
template <class T> struct H {{ K<T> k; char c[ask<T>()]; }};
int touch(...);
namespace legacy {{ int touch(const K<char> &); }}
namespace acme {{ int touch(const {touch}<long> &); }}\n"
        )
    };
    let of = |name, touch, main: &str| {
        let pre = format!("{MOVE}{main}");
        images(name, &dep(touch), &pre, &pre.replace("legacy", "acme"))
    };
    right(&[of("one-asks", "H", "int main() { return sizeof(flag(Tag{})) + 3; }\n")]);
    let both = of("both-ask", "K", "int main() { return flag(Tag{}); }\n");
    for standard in STANDARDS {
        let v = verify(&both, standard, WRONG, WRONG);
        assert_eq!(kind(&v), VerdictKind::Mismatch, "{standard}");
        let findings = &v.verdict.as_ref().unwrap().findings;
        let of: Vec<_> = findings.iter().map(|f| (f.kind, f.name.as_str())).collect();
        assert_eq!(of, [(FindingKind::DerivedChanged, "flag(Tag)::<definition>")], "{standard}");
    }
}

/// `probe` is defined in both images, and only the lost candidate asks for
/// it, in a constant expression. No compiler emits it for that, so the weak
/// declaration of the second unit stays null.
#[test]
fn a_body_asked_for_in_one_image_only_is_not_emitted() {
    let dep = "extern \"C\" inline int probe() { return 1; }
template <class T> int (*z)() = probe;
template <class T> struct K { char c[sizeof(z<T>)]; };
int value();\n";
    let second = "extern \"C\" [[gnu::weak]] int probe();
int value() { int (*volatile p)() = probe; return p ? 50 : 7; }\n";
    let p = program("second-unit", dep, "int main() { return value(); }\n");
    for standard in STANDARDS {
        let v = verify_with(&p, standard, RIGHT, RIGHT, Some(second));
        assert_eq!(kind(&v), VerdictKind::Verified, "{standard}: {:?}", v.verdict);
    }
}

/// By design: a program that takes the address of the function is refused,
/// although this one gives the same value.
#[test]
fn a_right_program_that_uses_the_function_is_refused() {
    let main = ADDRESS.replace("50 : 7", "7 : 7");
    let p = program("address", &format!("{WEAK}{FRIEND}"), &main);
    wrong(&[(p, RIGHT, RIGHT, "probe()", "K<int>")]);
}

/// The finding is not among the one-sided units that are only counted.
#[test]
fn a_found_definition_is_not_counted_as_one_sided() {
    let p = program("counted", &format!("{WEAK}{FRIEND}"), ADDRESS);
    let v = verify(&p, "c++20", WRONG, WRONG);
    let key = found("counted", &v, FindingKind::DerivedOnlyPost, "probe()", "K<int>");
    assert!(v.one_sided_derived.as_ref().unwrap().entries.iter().all(|e| e.key != key));
    assert_eq!(counter(&v, "verify.findings.derived_only_post"), Some(1));
}
