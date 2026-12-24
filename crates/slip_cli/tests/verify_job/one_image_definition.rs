//! A function that both images declare, and that an instantiation defines in
//! one of them (WP-696). `legacy` moves to `acme`, where a read-only candidate
//! is tried and lost. Trying it completes `K<int>`, whose friend defines the
//! function. Verify refuses an image with such a friend, right or wrong
//! (`spec/verify.md` §4 step 1b, WP-631); the right ones are lost moves, which
//! WP-711 owns.
//!
//! These tests read verdicts only, in C++17, C++20 and C++23. What the
//! programs give before and after the move is measured in
//! `migrate_run/one_image_definition.rs`: a wrong form gives 50 where it gave
//! 7, a right twin gives 7 on both sides.
use super::{FindingKind, Shard, Status, Tree, VerdictKind, declared_of, kind, rename_ns, write};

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

/// Verifies the move of `p`.
pub(super) fn verify(p: &Program, standard: &str) -> Shard {
    let at = format!("{} {standard}", p.name);
    let tree = Tree::new(
        &format!("one-image-{}-{standard}", p.name),
        &[("d.h", &p.dep), ("a.cpp", &p.pre)],
    );
    write(&tree.post.join("d.h"), &p.dep);
    write(&tree.post.join("a.cpp"), &p.post);
    let o = tree.observer_of("a.cpp", &[&format!("-std={standard}")]);
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{at}: {:?}", m.outcome);
    let declared = declared_of(&tree, rename_ns("acme", "legacy"), &["d.h"]);
    let v = tree.verify_with(&o, &tree.params(declared)).unwrap();
    assert_eq!(v.outcome.status, Status::Ok, "{at}: {:?}", v.outcome);
    v
}

/// The first finding of `v` is that an instantiation defines the friend
/// `entity`, and no tier waives it. `others` are the other findings.
fn found(at: &str, v: &Shard, entity: &str, others: &[(FindingKind, &str)]) {
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "{at}: {verdict:?}");
    assert!(v.by_outcome.is_none(), "{at}");
    let friend = format!("{entity}::<injected_friend>");
    let mut wanted = vec![(FindingKind::SideEffectUnplaced, &*friend)];
    wanted.extend(others);
    let mut findings: Vec<_> = verdict.findings.iter().map(|f| (f.kind, f.name.as_str())).collect();
    findings.sort_by_key(|f| f.0 != FindingKind::SideEffectUnplaced);
    assert_eq!(findings, wanted, "{at}");
}

/// Each program with the friend that is found.
fn refused(programs: &[(Program, &str)]) {
    for standard in STANDARDS {
        for (p, entity) in programs {
            found(&format!("{} {standard}", p.name), &verify(p, standard), entity, &[]);
        }
    }
}

/// Known losses, owner WP-711.
fn lost_moves(programs: &[(Program, &str)]) {
    refused(programs);
}

fn right(programs: &[Program]) {
    for standard in STANDARDS {
        for p in programs {
            let v = verify(p, standard);
            assert_eq!(kind(&v), VerdictKind::Verified, "{} {standard}: {:?}", p.name, v.verdict);
        }
    }
}

const TEMPLATE: &str = "template <class> int flag(type-parameter-0-0)";

#[test]
fn a_friend_defined_in_the_post_image_only_is_found() {
    let inline = "inline int run() { return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }
int main() { return run(); }\n";
    refused(&[
        (program("weak", &format!("{WEAK}{FRIEND}"), ADDRESS), "probe()"),
        (program("flag", &format!("{FLAG}{RUN}"), RUNS), "flag(Tag)"),
        (program("inline", FLAG, inline), "flag(Tag)"),
    ]);
}

#[test]
fn a_friend_template_defined_in_the_post_image_only_is_found() {
    let weak = "template <class U> [[gnu::weak]] int probe(U);
template <class T> struct K { template <class U> friend int probe(U) { return 1; } };\n";
    let address = "int main() { int (*volatile p)(int) = probe<int>; return p ? 50 : 7; }\n";
    let explicit = FLAG_TEMPLATE.replace(
        "template <class T> struct",
        "extern template int flag<Tag>(Tag);\ntemplate <class T> struct",
    );
    refused(&[
        (program("template", &format!("{FLAG_TEMPLATE}{RUN}"), RUNS), TEMPLATE),
        (program("template-weak", weak, address), "template <class> int probe(type-parameter-0-0)"),
        // An explicit instantiation declaration is no explicit specialisation.
        (program("template-extern", &format!("{explicit}{RUN}"), RUNS), TEMPLATE),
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
    let after = moved.replace("legacy", "acme");
    refused(&[
        (program("block-extern", FRIEND, block), "probe()"),
        (program("plain-class", &format!("{plain}{RUN}"), RUNS), "flag(Tag)"),
        (program("member-class", &format!("{WEAK}{member}"), ADDRESS), "probe()"),
        (program("base", &format!("{WEAK}{base}"), ADDRESS), "probe()"),
        (images("extern-outer", &outer, &moved, &after), "probe()"),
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
    refused(&[
        (lost("lost-weak", &format!("{WEAK}{FRIEND}"), ADDRESS), "probe()"),
        (lost("lost-template", &format!("{FLAG_TEMPLATE}{run}"), RUNS), TEMPLATE),
    ]);
    let hidden = "template <class T> struct K { friend int probe(K) { return 1; } };\n";
    right(&[lost("lost-hidden", hidden, SEVEN)]);
}

/// The class alone declares the friend, asked for or not.
#[test]
fn a_hidden_friend_is_accepted() {
    let hidden = "template <class T> struct K { friend constexpr int probe(K) { return 1; } };\n";
    let asked = |name, what: &str| {
        let touch = TOUCH.replace('K', "H");
        let dep = format!("{hidden}template <class T> struct H {{ char c[{what}]; }};\n{touch}");
        let pre = format!("{MOVE}{SEVEN}");
        images(name, &dep, &pre, &pre.replace("legacy", "acme"))
    };
    right(&[
        program("hidden", hidden, SEVEN),
        asked("hidden-sizeof", "sizeof(probe(K<T>()))"),
        asked("hidden-called", "probe(K<T>())"),
    ]);
}

/// Nothing sees the definition, or `main` gives 7 for both answers.
#[test]
fn right_programs_with_a_definition_in_one_image_are_lost_moves() {
    let weak = format!("{WEAK}{FRIEND}");
    let size = "int main() { return sizeof(flag(Tag{})) + 3; }\n";
    lost_moves(&[
        (program("unused-weak", &weak, SEVEN), "probe()"),
        (program("unused-flag", FLAG, SEVEN), "flag(Tag)"),
        (program("unused-template", FLAG_TEMPLATE, SEVEN), TEMPLATE),
        (program("sizeof", FLAG, size), "flag(Tag)"),
        (program("address", &weak, &ADDRESS.replace("50 : 7", "7 : 7")), "probe()"),
    ]);
}

/// Both images have the definition: through `K<char>`, and the body is asked
/// for in one, or by an explicit instantiation definition.
#[test]
fn right_programs_with_the_definition_in_both_images_are_lost_moves() {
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
    let weak = format!("{WEAK}{FRIEND}");
    lost_moves(&[
        (
            asks(
                "both-weak",
                &weak,
                "int (*q)() = probe; return q == nullptr ? 2 : 1;",
                "int main() { return sizeof(probe()) + 3; }\n",
            ),
            "probe()",
        ),
        (asks("both-flag", FLAG, flag, size), "flag(Tag)"),
        (asks("both-template", FLAG_TEMPLATE, flag, size), TEMPLATE),
        (
            candidate(
                "both-explicit",
                &weak,
                "template struct K<int>;\n",
                &ADDRESS.replace("50 : 7", "7 : 50"),
            ),
            "probe()",
        ),
    ]);
}

/// The definition comes from another class in each image. When both images
/// ask for it, the two bodies are a finding too.
#[test]
fn definitions_by_two_instantiations_are_found() {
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
    let size = "int main() { return sizeof(flag(Tag{})) + 3; }\n";
    lost_moves(&[(of("one-asks", "H", size), "flag(Tag)")]);
    let both = of("both-ask", "K", "int main() { return flag(Tag{}); }\n");
    for standard in STANDARDS {
        let v = verify(&both, standard);
        let bodies = (FindingKind::DerivedChanged, "flag(Tag)::<definition>");
        found(&format!("both-ask {standard}"), &v, "flag(Tag)", &[bodies]);
    }
}

/// `probe` is defined in both images, and only the lost candidate asks for
/// it, in a constant expression. No compiler emits it for that.
#[test]
fn a_body_asked_for_in_one_image_only_is_accepted() {
    let dep = "extern \"C\" inline int probe() { return 1; }
template <class T> int (*z)() = probe;
template <class T> struct K { char c[sizeof(z<T>)]; };
int value();\n";
    right(&[program("second-unit", dep, "int main() { return value(); }\n")]);
}
