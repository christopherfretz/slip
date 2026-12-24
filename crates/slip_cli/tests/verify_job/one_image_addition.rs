//! A declaration that an instantiation makes of a function in one image, and
//! that says what no other declaration of the function does
//! (`spec/verify.md` §4 step 3 "Added by an instantiation in one image only",
//! WP-696). The programs are those of `one_image_definition`: `legacy` moves
//! to `acme`, where a candidate is tried and lost, and trying it completes
//! `K<int>`, whose friend redeclares `probe`. The standards are C++17, C++20
//! and C++23. These tests read verdicts only: `migrate_run/one_image_addition.rs`
//! measures what the programs give before and after the move.
use super::one_image_definition::{Program, STANDARDS, program, verify};
use super::{Shard, VerdictKind, kind};

const START: &str = "inline int n = 7;\n";
/// `probe` runs at start-up when a declaration makes it a constructor.
const CONSTRUCTOR: &str = "int probe() { n = 50; return 1; }\nint main() { return n; }\n";
const CALL: &str = "int probe() { return 1; }\nint main() { return probe() + 6; }\n";
const CALL_7: &str = "int main() { return probe(7); }\n";

/// `first` declares the function, and the friend of `K` is `friend`.
fn friend(name: &'static str, first: &str, friend: &str, main: &str) -> Program {
    program(
        name,
        &format!("{START}{first}\ntemplate <class T> struct K {{ friend {friend} }};\n"),
        main,
    )
}

/// The finding of `v`: `entity`'s own unit, for what the instantiation adds.
fn found(at: &str, v: &Shard, entity: &str) {
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "{at}: {verdict:?}");
    // R1: no tier waives it.
    assert!(v.by_outcome.is_none(), "{at}");
    assert!(verdict.findings.iter().any(|f| f.name == entity), "{at}: {:?}", verdict.findings);
    let blame = v.blame.as_ref().unwrap();
    assert!(blame.names.iter().any(|n| n == "added_by_instantiation"), "{at}: {:?}", blame.names);
}

fn refused(entity: &str, programs: &[Program]) {
    for standard in STANDARDS {
        for p in programs {
            found(&format!("{} {standard}", p.name), &verify(p, standard), entity);
        }
    }
}

fn right(programs: &[Program]) {
    for standard in STANDARDS {
        for p in programs {
            let v = verify(p, standard);
            assert_eq!(kind(&v), VerdictKind::Verified, "{} {standard}: {:?}", p.name, v.verdict);
        }
    }
}

/// GCC merges an attribute of the friend into the function. Clang does not.
#[test]
fn an_attribute_that_a_friend_adds_is_found() {
    let constructor = "__attribute__((constructor)) int probe();";
    refused("probe()", &[friend("constructor", "int probe();", constructor, CONSTRUCTOR)]);
    let folds = "__attribute__((noinline)) int probe(int) { n += 1; __asm__(\"\"); return 1; }
int main() { int s = probe(1); s += probe(1); return n == 9 ? 7 : 50 + 0 * s; }\n";
    let pure = "__attribute__((const)) int probe(int);";
    refused("probe(int)", &[friend("const", "int probe(int);", pure, folds)]);
}

/// Refused by design, though these programs keep their value: the image has a
/// declaration that says more.
#[test]
fn everything_that_a_friend_adds_is_found() {
    let probe = |name, text| friend(name, "int probe();", text, CALL);
    // The body is instantiated for its return type.
    let block = "int probe();
template <class T> struct K {
  template <class U> static auto go() { extern __attribute__((cold)) int probe(); return 1; }
  char c[sizeof(go<T>())];
};\n";
    refused(
        "probe()",
        &[
            probe("inline", "inline int probe();"),
            probe("weak", "__attribute__((weak)) int probe();"),
            probe("nodiscard", "__attribute__((warn_unused_result)) int probe();"),
            program("block-extern", block, CALL),
        ],
    );
    let nonnull = "int probe(int *p __attribute__((nonnull)));";
    let main = "int probe(int *p) { return *p; }\nint main() { int v = 7; return probe(&v); }\n";
    refused("probe(int *)", &[friend("nonnull", "int probe(int *);", nonnull, main)]);
    let main = "int S::f() { return 7; }\nint main() { return S().f(); }\n";
    let member = "__attribute__((cold)) int S::f();";
    refused("S::f()", &[friend("cold", "struct S { int f(); };", member, main)]);
    let main = "void stop() { throw 1; }\nint main() { return 7; }\n";
    let noreturn = "__attribute__((noreturn)) void stop();";
    refused("stop()", &[friend("noreturn", "void stop();", noreturn, main)]);
    let template = "template <class U> int probe(U u) { return u; }
template <class T> struct K { template <class U> friend __attribute__((cold)) int probe(U); };\n";
    let entity = "template <class> int probe(type-parameter-0-0)";
    refused(entity, &[program("template", template, CALL_7)]);
}

/// The friend declares the function again, and says nothing new.
#[test]
fn a_friend_that_adds_nothing_is_accepted() {
    let constructor = "__attribute__((constructor)) int probe();";
    let started = CONSTRUCTOR.replace("return n;", "return n - 43;");
    let template = "template <class U> int probe(U u) { return u; }";
    right(&[
        friend("plain", "int probe();", "int probe();", CONSTRUCTOR),
        friend("again-constructor", constructor, constructor, &started),
        friend(
            "again-inline",
            "inline int probe();",
            "inline int probe();",
            &format!("inline {CALL}"),
        ),
        // Kiln copies the default of the first declaration to the friend.
        friend(
            "again-default",
            "int probe(int = 1);",
            "int probe(int);",
            "int probe(int a) { return a; }\nint main() { return probe() + 6; }\n",
        ),
        // The two declarations name their parameters.
        friend(
            "again-parameter",
            "int probe(int *a __attribute__((nonnull)), int);",
            "int probe(int *b __attribute__((nonnull)), int);",
            "int probe(int *p, int) { return *p; }\nint main() { int v = 7; return probe(&v, 1); }\n",
        ),
        program(
            "plain-template",
            &format!(
                "{template}\ntemplate <class T> struct K {{ template <class U> friend int probe(U); }};\n"
            ),
            CALL_7,
        ),
    ]);
}

/// `K<char>` adds the attribute in both images, `K<int>` again in one.
#[test]
fn what_two_instantiations_add_is_added_once() {
    let mut p = friend("both", "int probe();", "__attribute__((constructor)) int probe();", CALL);
    p.dep.push_str("constexpr int z = sizeof(K<char>);\n");
    right(&[p]);
}

/// A block-scope using-declaration writes the entity that it names (WP-602),
/// not its declarations: the friend's is one more in one image, which is no
/// difference, and what it adds is found in the unit of `probe`.
#[test]
fn a_block_scope_using_declaration_names_the_function_in_both_images() {
    let constructor = "__attribute__((constructor)) int probe();";
    let named = "int probe() { n = 50; return 1; }
int read() { using ::probe; return sizeof(probe()) == sizeof(int) ? n : 0; }
int main() { return read(); }\n";
    let using = |name, text| friend(name, "int probe();", text, named);
    refused("probe()", &[using("using-adds", constructor)]);
    right(&[using("using-plain", "int probe();")]);
}

/// The default argument of a block-scope declaration is its own
/// ([dcl.fct.default]/4): the row does not read it. The finding is of the
/// order unit, which does not hold such a default (a known loss, before
/// WP-696 too).
#[test]
fn a_default_argument_at_block_scope_is_not_added() {
    let dep = "int probe(int);
template <class T> struct K {
  template <class U> static auto go() { extern int probe(int = 1); return 1; }
  char c[sizeof(go<T>())];
};\n";
    let main = "int probe(int v) { return v; }\nint main() { return probe(7); }\n";
    for standard in STANDARDS {
        let v = verify(&program("block-default", dep, main), standard);
        let findings = &v.verdict.as_ref().unwrap().findings;
        let names: Vec<_> = findings.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["<order>"], "{standard}");
        let blame = v.blame.as_ref().map(|b| b.names.clone()).unwrap_or_default();
        assert!(!blame.iter().any(|n| n == "added_by_instantiation"), "{standard}: {blame:?}");
    }
}
