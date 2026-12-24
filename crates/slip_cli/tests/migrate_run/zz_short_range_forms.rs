//! Probes: the operator forms the package lists, in every mode and standard.
use super::*;
use crate::wp571_split::migrate_values;

const DECLS: &str = "\
#include <initializer_list>
#define ID(x) x
#define ADD(x, y) ((x) + (y))
namespace legacy {
struct C {
  int v; int n = 2;
  C() : v(1) {}
  C(int x) : v(x) {}
  C(const C&) = default;
  C(std::initializer_list<C>) : v(4), n(6) {}
  int operator()(int k) const { return v + k; }
  int operator[](int k) const { return v * k; }
  const C* operator->() const { return this; }
};
inline int operator+(C a, C b) { return a.v * 2 + b.v; }
inline int operator+(C a, int b) { return a.v * 3 + b; }
inline int operator-(C a) { return a.v + 3; }
inline int operator!(C a) { return a.v + 5; }
}
";
const EXT: &str = "\
#include <initializer_list>
struct X { int v; int n = 2; X() : v(1) {} X(int x) : v(x) {} X(const X&) = default; X(std::initializer_list<X>) : v(4), n(6) {} };
namespace legacy { struct T {}; inline int operator+(X a, X b) { return a.v * 2 + b.v; } inline int operator-(X a) { return a.v + 3; } }
";

fn forms() -> Vec<(&'static str, String)> {
    let body = |d: &str, pre: &str, e: &str| format!("{d}{pre}int main() {{ {e} }}\n");
    vec![
        (
            "call",
            body(DECLS, "", "return legacy::C{legacy::C{}}(2) + legacy::C{(legacy::C{})}(3);"),
        ),
        (
            "index",
            body(DECLS, "", "return legacy::C{legacy::C{}}[2] + legacy::C{(legacy::C{})}[3];"),
        ),
        (
            "arrow",
            body(DECLS, "", "return legacy::C{legacy::C{}}->v + legacy::C{(legacy::C{})}->n;"),
        ),
        (
            "member",
            body(
                DECLS,
                "",
                "legacy::C a(3); return (a + legacy::C{(legacy::C{})}.n) + legacy::C{(legacy::C{})}.n;",
            ),
        ),
        ("unary", body(DECLS, "", "return -legacy::C{legacy::C{}} + !legacy::C{(legacy::C{})};")),
        (
            "macro",
            body(
                DECLS,
                "",
                "legacy::C a(3); return ID(legacy::C{legacy::C{}} + a) + ADD(a, legacy::C{(legacy::C{})}) + (ID(legacy::C{legacy::C{}}) + a);",
            ),
        ),
        (
            "usingdecl",
            body(
                EXT,
                "using legacy::operator+; using legacy::operator-;\n",
                "legacy::T t; (void)t; X a(3); return (X{X{}} + a) + (a + X{(X{})}) + (-X{X{}});",
            ),
        ),
        (
            "usingdir",
            body(
                EXT,
                "using namespace legacy;\n",
                "T t; (void)t; X a(3); return (X{X{}} + a) + (a + X{(X{})}) + (-X{X{}});",
            ),
        ),
    ]
}

#[test]
fn zz_forms() {
    let mut wrong = vec![];
    for (name, main) in forms() {
        for standard in ["c++17", "c++20", "c++23"] {
            for (mode, opts) in MODES {
                let tag = format!("zz-form-{name}-{standard}-{mode}");
                let (run, values) = migrate_values(standard, &tag, &main, &[], "", opts, None);
                let mut gcc = vec![];
                if !run.patch.is_empty() {
                    let src = run.root.join("src");
                    for (which, file) in
                        [("pre", src.join("m.cpp")), ("post", published_image(&run))]
                    {
                        let mut c = oracle::find_subject(&["g++-13"]).unwrap().command();
                        c.env("PATH", std::env::var_os("PATH").unwrap());
                        gcc.push(compile_and_exit_code(&mut c, &src, &file, &run.root.join(which)));
                    }
                }
                let site: Vec<_> = run
                    .patch
                    .lines()
                    .filter(|l| l.starts_with('+') && l.contains("main"))
                    .collect();
                println!(
                    "ROW {tag} stop={} clang={:?} gcc={gcc:?} {site:?}",
                    run.stop(),
                    [values[0].0, values[1].0]
                );
                let text = main.lines().last().unwrap().replace("legacy", "acme");
                let ok = values[0].0 == values[1].0
                    && gcc.windows(2).all(|w| w[0] == w[1])
                    && site.iter().all(|l| l[1..] == text);
                if !ok {
                    println!("{}", run.patch);
                    wrong.push(tag);
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn zz_engine_loss_reason() {
    for (name, e) in [
        ("qualified", "legacy::operator+(a, a)"),
        ("infix", "a + a"),
        ("named", "legacy::add(a, a)"),
    ] {
        let main = format!(
            "{HEADER}\nnamespace legacy {{ inline int add(C a, C b) {{ return a.v + b.v; }} }}\n\
             int main() {{ legacy::C a(3); return {e}; }}\n"
        );
        let run = migrate_at("c++20", &format!("zz-loss-{name}"), &main, &[], "", ENGINE, None);
        println!("LOSS {name} stop={} patch={} {:?}", run.stop(), run.patch.len(), run.summary);
    }
}
