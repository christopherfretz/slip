//! What stays for a reader that the comparison of the emitted code refuses is
//! what owns the symbol (`spec/landed/migrate/WP-863.md`), in runs of the
//! command with each compiler.

use super::emitted_images::{Compiler, Program, Ran, STANDARDS, clang, gccs};
use super::wp463_ladders::rows;
use super::wp584_compilers::code_at;
use super::*;

const JUDGED: &str = "--judged-control";
const O2: &[&str] = &["-O2"];

fn compilers(what: &str) -> Vec<Compiler> {
    let mut all = gccs(what);
    all.push(clang());
    all
}

/// Of the one reader that was refused: the reason, `[named, held, steps]`, and
/// what the comparison says in the end.
fn price(ran: &Ran) -> (&str, [u64; 3], &str) {
    let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}: {}", ran.at, ran.said) };
    let text = |key| get_str(reader, key).unwrap();
    let count = |key| get_u64(reader, key).unwrap();
    let counts = ["named_movers", "held_movers", "narrow_steps"].map(count);
    (text("reason"), counts, text("now"))
}

/// A member that counts letters of its own name.
const SPELLED: &str = "__attribute__((noinline)) int spelled() {
  int n = 0;
  for (const char *p = __PRETTY_FUNCTION__; *p; ++p) n += *p == 'l';
  return n;
}";

/// §3: a difference in a member keeps its class, and the rest moves: for a plain
/// class, one in an unnamed namespace, and the template of a specialisation. g++
/// writes a local copy of the member without its unused argument.
#[test]
fn wp863_a_difference_in_a_member_keeps_its_class() {
    let _back_out = back_out::back_out();
    let forms = [
        ("plain", format!("struct K {{ {SPELLED} }};"), "K"),
        ("unnamed", format!("namespace {{ struct K {{ {SPELLED} }}; }}"), "K"),
        ("template", format!("template <class T> struct K {{ {SPELLED} }};"), "K<int>"),
    ];
    for (tag, class, name) in &forms {
        let main = format!(
            "namespace legacy {{\nstruct Free {{ int v; }};\n{class}\n}}
int main() {{ return legacy::{name}{{}}.spelled() + legacy::Free{{4}}.v; }}\n"
        );
        let program = Program { tag: &format!("owner-{tag}"), dep: "", main: &main };
        for compiler in &compilers("a difference in a member") {
            for standard in STANDARDS {
                let ran = program.run_with(compiler, standard, JUDGED, O2);
                let (reason, counts, now) = price(&ran);
                // Clang computes the number, and g++ has the text.
                let what = [
                    "the operand 3 became 2",
                    "a changed text is not accepted yet: no accepted pair",
                ];
                assert!(reason.ends_with(what[usize::from(compiler.name != "clang")]), "{reason}");
                assert_eq!((counts, now), ([1, 0, 1], "equal"), "{}: {reason}", ran.at);
                let line = format!(
                    "+int main() {{ return legacy::{name}{{}}.spelled() + acme::Free{{4}}.v; }}"
                );
                assert!(ran.patch.contains(&line), "{}: {}", ran.at, ran.patch);
                ran.published(compiler, standard, [7; 2]);
            }
        }
    }
}

/// §3: a static local is of the function that it is in. At `-O2` only `main`
/// uses it, which does not move. A name that the program gives by hand is the one
/// that the static local gets when its function moves, and with g++ both are then
/// one object: 11 and not 7. Clang gives the object another name.
#[test]
fn wp863_a_static_local_keeps_its_function() {
    let _back_out = back_out::back_out();
    let main = "extern __attribute__((weak)) int taken __asm__(\"_ZZN4acme5countEvE1n\");
namespace legacy {
struct Free { int v; };
inline int count() { static int n = 3; return n++; }
}
int main() { return legacy::count() + legacy::Free{4}.v + (&taken ? taken : 0); }\n";
    let program = Program { tag: "owner-static", dep: "", main };
    for standard in STANDARDS {
        for compiler in &gccs("a static local with a name that is taken") {
            let ran = program.run_with(compiler, standard, JUDGED, O2);
            let (reason, counts, now) = price(&ran);
            assert!(reason.ends_with("has no name for the symbol"), "{}: {reason}", ran.at);
            assert_eq!((counts, now), ([1, 0, 1], "equal"), "{}", ran.at);
            assert!(ran.patch.contains("+int main() { return legacy::count() + acme::Free"));
            ran.published(compiler, standard, [7; 2]);
            let moved = ran.root.join("src/moved.cpp");
            fs::write(&moved, main.replace("legacy", "acme")).unwrap();
            assert_eq!(code_at(standard, &ran.root, (compiler.build)(), &moved), Some(11));
        }
        let ran = program.run_with(&clang(), standard, JUDGED, O2);
        assert!(rows(&ran.summary, "unconfirmed").is_empty(), "{}", ran.at);
        assert!(ran.patch.contains("+int main() { return acme::count() + acme::Free"));
        ran.published(&clang(), standard, [7; 2]);
    }
}

/// STATED LIMIT, §3: the front end's list has no row for the type descriptor of an
/// enumeration, so the refusal names `k`, which throws it. That `k` stays cures
/// nothing, and then all of the file stays. `E` alone would do.
#[test]
fn wp863_limit_the_type_descriptor_of_an_enumeration_has_no_owner() {
    let _back_out = back_out::back_out();
    let main = "namespace legacy {
enum class E { a };
struct Free { int v; };
inline int k() { try { throw E::a; } catch (E) { return 3; } return 0; }
}
int main() { return legacy::k() + legacy::Free{4}.v; }\n";
    let program = Program { tag: "owner-enum", dep: "", main };
    for compiler in &compilers("a thrown enumeration") {
        for standard in STANDARDS {
            let ran = program.run_with(compiler, standard, JUDGED, &[]);
            ran.refused_for("a type descriptor shows nothing but its own name");
            let (_, counts, now) = price(&ran);
            assert_eq!((counts, now), ([1, 2, 1], "unchanged"), "{}", ran.at);
        }
    }
}
