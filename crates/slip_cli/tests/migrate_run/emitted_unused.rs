//! The names of functions that the source uses nowhere by the front end's mark
//! and that the compiler writes all the same (`spec/migrate.md`, kind 41).

use super::emitted_images::{LADDERS, Program, Ran, STANDARDS, clang, gccs};

/// Runs `main` for every compiler, standard and mode at `level`.
fn each(tag: &str, main: &str, level: &str, check: impl Fn(&str, &str, &Ran)) {
    let program = Program { tag, dep: "", main };
    let mut compilers = gccs("a name without a use");
    compilers.push(clang());
    for compiler in &compilers {
        for standard in STANDARDS {
            for mode in LADDERS {
                let ran = program.run_with(compiler, standard, mode, &[level]);
                if tag.ends_with("-twin") {
                    ran.published(compiler, standard, [7, 7]);
                }
                check(compiler.name, standard, &ran);
            }
        }
    }
}

/// g++ writes `legacy::base::get` in `ask` alone, where it compares it with the
/// entry of the vtable. The assembler name of `other::g` is the one that it
/// gets by its move: the call in `main` would reach it.
#[test]
fn wp713_a_virtual_function_that_only_a_resolved_call_names_has_its_name() {
    let main = "namespace legacy {
struct S { int v; };
struct base { virtual int get(S s) const { return s.v; } };
}
namespace other { extern int g(int) __asm__(\"_ZNK4acme4base3getENS_1SE\"); }
int ask(const legacy::base *b) { return b->get(legacy::S{6}); }
int main(int n, char **) {
    if (n > 9) return ask(reinterpret_cast<legacy::base *>(&n)) + other::g(n);
    return 7;
}
";
    // Clang calls through the vtable alone.
    each("resolved", main, "-O3", |compiler, _, ran| {
        assert!(ran.patch.is_empty() || compiler == "clang", "{}", ran.at);
    });
    let twin = main.replace(" + other::g(n)", "");
    each("resolved-twin", &twin, "-O3", |_, _, _| {});
}

/// A call of the builtin does not mark `memchr`, which so has no row. g++
/// writes the call under the name that the source gives it, and that name is
/// the one `legacy::f` gets. In the right twin nobody gets it.
#[test]
fn wp713_a_name_that_only_a_builtin_writes_is_no_movers() {
    let main =
        "extern \"C\" void *memchr(const void *, int, unsigned long) __asm__(\"_ZN4acme1fEi\");
namespace legacy { __attribute__((noinline)) int f(int v) { return v; } }
int find(const char *s, int c, unsigned long n) { return __builtin_memchr(s, c, n) != nullptr; }
int main(int n, char **v) { return n > 9 ? find(v[0], n, n) : legacy::f(7); }
";
    // Clang calls `memchr`.
    each("builtin", main, "-O2", |compiler, _, ran| {
        assert!(ran.patch.is_empty() || compiler == "clang", "{}", ran.at);
    });
    let twin = main.replace(" __asm__(\"_ZN4acme1fEi\")", "");
    each("builtin-twin", &twin, "-O2", |_, _, _| {});
}

/// At `-O0` g++ writes a static function that nothing uses. It has no row, and
/// needs none: a local symbol is found by what it holds.
#[test]
fn wp713_a_static_function_that_nothing_uses_needs_no_name() {
    let main = "namespace legacy {
struct S { int v; };
static int idle(S s) { return s.v; }
inline int f() { return 7; }
}
int main() { return legacy::f(); }
";
    each("idle-twin", main, "-O0", |_, _, _| {});
}
