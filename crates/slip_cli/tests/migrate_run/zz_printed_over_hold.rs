//! A changed text that a compiler makes (`__PRETTY_FUNCTION__`) is cured by the
//! stay of the function that it names. An argument that another file prints, in
//! a function that is never used, must not take the publication away.

use super::emitted_images::{Program, clang, gccs};
use super::wp584_compilers::{code_at, published};
use super::wp636_stays::control;
use super::*;

const DEP: &str = "namespace lib { struct Present { int v; }; inline int present() { return 1; } }
const char *volatile last;
#define SAID(x) say(#x, x)
__attribute__((noinline)) static int say(const char *t, int v) {
  last = t; t = last; int n = 0; while (*t) n += *t++; return n % 50 + v; }
";

const MAIN: &str = "namespace app {
struct S { int v; };
inline int use(S s) { return s.v; }
__attribute__((noinline)) inline int who() { return say(__PRETTY_FUNCTION__, 1); }
inline int other() { return use(S{2}); }
}
inline int never_used() { return SAID(app::S{1}.v); }
int main() { return app::who() + app::other() + use(app::S{3}); }
";

#[test]
fn zz_an_unused_printed_argument_does_not_stop_the_publication() {
    let program = Program { tag: "zz-over", dep: DEP, main: MAIN };
    let mut compilers = gccs("zz over hold");
    compilers.push(clang());
    for compiler in compilers {
        for standard in ["c++17", "c++23"] {
            let spaces = ["app", "lib"];
            let ran = program
                .run_between(spaces, &compiler, standard, "--judged-control", &["-O0"], &[]);
            let at = &ran.at;
            let stays = control(&ran.summary).get("stays");
            assert!(!ran.patch.is_empty(), "{at}: nothing is published; stays {stays:?}");
            let [before, after] = [ran.root.join("src/m.cpp"), published(&ran.root)]
                .map(|file| code_at(standard, &ran.root, (compiler.build)(), &file));
            assert_eq!(before, after, "{at}");
        }
    }
}
