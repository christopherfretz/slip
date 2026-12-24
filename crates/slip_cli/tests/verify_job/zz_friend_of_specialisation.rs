//! A friend declaration of an instantiated class can name a specialisation of
//! a function template and add an attribute to it. Clang 19 merges it, GCC 13
//! and 14 do not. The image after the move is a different program.
use super::one_image_definition::{Program, RIGHT, STANDARDS, WRONG, program, verify};
use super::{VerdictKind, kind};

const PROBE: &str = "inline int n = 7;
template <class U> int probe();
template <> int probe<int>();\n";
const STARTED: &str =
    "template <> int probe<int>() { n = 50; return 1; }\nint main() { return n; }\n";

fn friend(name: &'static str, friend: &str) -> Program {
    let class = format!("template <class T> struct K {{ friend {friend} }};\n");
    program(name, &format!("{PROBE}{class}"), STARTED)
}

#[test]
fn an_attribute_that_a_friend_adds_to_a_specialisation_is_found() {
    for p in [
        friend("specialisation", "__attribute__((constructor)) int probe<int>();"),
        friend("dependent-specialisation", "__attribute__((constructor)) int probe<T>();"),
    ] {
        for standard in STANDARDS {
            let v = verify(&p, standard, WRONG, RIGHT);
            assert_eq!(kind(&v), VerdictKind::Mismatch, "{} {standard}: {:?}", p.name, v.verdict);
        }
    }
}

/// The default argument of a block-scope declaration is its own
/// ([dcl.fct.default]/4): the row `added` does not read it
/// (`spec/digest-kinds.md` §1.7, item 3).
#[test]
fn a_default_argument_at_block_scope_is_not_added() {
    let dep = "int probe(int);
template <class T> struct K {
  template <class U> static auto go() { extern int probe(int = 1); return 1; }
  char c[sizeof(go<T>())];
};\n";
    let main = "int probe(int v) { return v; }\nint main() { return probe(7); }\n";
    for standard in STANDARDS {
        let v = verify(&program("block-default", dep, main), standard, RIGHT, RIGHT);
        let names = v.blame.as_ref().map(|b| b.names.clone()).unwrap_or_default();
        assert!(!names.iter().any(|n| n == "added_by_instantiation"), "{standard}: {names:?}");
    }
}
