//! A block-scope declaration that an instantiation makes, in the forms that
//! the row `added` and the friend finding do not see. Each program gives 7
//! before the move and 50 after it with a compiler of the test, so no mode
//! may publish the image.
use super::one_image_definition::{
    ENGINE, LADDERS, ORDINARY, Program, STANDARDS, migrate, program,
};
use super::*;

fn not_published(programs: &[Program]) {
    let mut published = vec![];
    for p in programs {
        for (mode, options, _) in [ENGINE, LADDERS, ORDINARY] {
            for standard in STANDARDS {
                let at = format!("zz-{}-{mode}-{standard}", p.name);
                let (root, _) = migrate(p, &at, standard, options);
                let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                if !patch.is_empty() {
                    published.push(at);
                }
            }
        }
    }
    assert!(published.is_empty(), "published: {published:#?}");
}

/// The body declares `flag` before `K<int>` is complete, and the friend of
/// `K<int>` defines it. Clang 19, Clang 22 and GCC 14: 7 before, 50 after
/// (the function template and the `lost` form: Clang only).
#[test]
fn zz_a_friend_that_defines_what_an_instantiated_body_declared() {
    let friend = "template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };\n";
    let body = "{ constexpr int flag(Tag); return __builtin_constant_p(flag(Tag{})) ? 50 : 7; }";
    let lambda = format!(
        "struct Tag {{ }};\ninline constexpr auto run = [](auto) {body};\n\
         constexpr int y = sizeof(run(1));\n{friend}"
    );
    let function = format!(
        "struct Tag {{ }};\ntemplate <class U> auto run(U) {body}\n\
         constexpr int y = sizeof(run(1));\n{friend}"
    );
    let main = "int main() { return run(1); }\n";
    let mut lost = program("define-lost", &function.replace("50 : 7", "7 : 50"), main);
    lost.dep = lost.dep.replace("namespace acme {", "namespace acme { }\nnamespace legacy {");
    not_published(&[
        program("define-lambda", &lambda, main),
        program("define-function", &function, main),
        lost,
    ]);
}

/// The body of a generic lambda adds an attribute. With `const` Clang 19 and
/// 22 give 7 before and 50 after; with the constructor of a local class's
/// friend GCC 14 does. The same body in a function template is refused.
#[test]
fn zz_an_attribute_that_a_generic_lambda_adds() {
    let of = |body: &str| {
        format!(
            "inline int n = 7;\nint probe(int);\nint start();\n\
             inline constexpr auto L = [](auto) {{ {body} return 1; }};\n\
             template <class T> struct K {{ char c[sizeof(L(T()))]; }};\n"
        )
    };
    let first = of("extern __attribute__((const)) int probe(int);")
        .replace("int probe(int);\nint start();\n", "");
    let twice = "int probe(int);
int main() { int s = probe(1); s += probe(1); return n == 9 ? 7 : 50 + 0 * s; }\n";
    let local = of("int start(); struct S { friend __attribute__((constructor)) int start(); };");
    not_published(&[
        program("lambda-const", &first, twice),
        program(
            "lambda-local-friend",
            &local,
            "int start() { n = 50; return 1; }\nint main() { return n; }\n",
        ),
    ]);
}
