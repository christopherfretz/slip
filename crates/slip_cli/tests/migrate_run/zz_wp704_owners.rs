//! Probe: what a run does when a second narrow step is for symbols without a
//! name that are refused after a difference.

use super::emitted_images::{Compiler, Program, STANDARDS, clang, gccs};
use super::wp463_ladders::rows;
use super::*;

#[test]
fn zz_wp863_a_second_narrow_step_after_a_difference() {
    let main = "namespace legacy {
struct Free { int v; };
__attribute__((noinline)) int run() { return (int)__builtin_strlen(__PRETTY_FUNCTION__); }
enum class E { a };
__attribute__((noinline)) int k() { try { throw E::a; } catch (E) { return 3; } return 0; }
}
int main() { return legacy::run() + legacy::k() + legacy::Free{4}.v; }\n";
    let program = Program { tag: "zz-two-steps", dep: "", main };
    let mut compilers: Vec<Compiler> = gccs("two narrow steps");
    compilers.push(clang());
    for compiler in &compilers {
        for standard in STANDARDS {
            let ran = program.run_with(compiler, standard, "--judged-control", &["-O2"]);
            let [reader] = rows(&ran.summary, "unconfirmed") else {
                panic!("{}: {}", ran.at, ran.said)
            };
            let counts = ["named_movers", "held_movers", "narrow_steps"]
                .map(|key| get_u64(reader, key).unwrap());
            assert_eq!(counts, [2, 2, 2], "{}", ran.at);
        }
    }
}
