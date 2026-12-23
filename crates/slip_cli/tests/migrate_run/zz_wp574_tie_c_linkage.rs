//! WP-574. A tie holds a directive in a linkage block, beside a macro use that defines a
//! `constexpr` or `inline` function with C language linkage. The definition stays, and its declaration, its
//! parameter type and the template that calls it move. Verify accepts every reader, and
//! Clang keeps the value. GCC finds no definition for the declaration that moved. No run
//! may publish an image that a compiler builds to another value or cannot link.
use super::wp571_split::{LADDERS, migrate_at};
use super::*;

const MAIN: &str = "#include \"dep/dep.h\"\n\
    namespace legacy { int f() { return 0; } using namespace detail; }\n\
    int g();\nint main() { return g(); }\n";

fn source(kind: &str, user: &str) -> String {
    format!(
        "#include \"dep/dep.h\"\nnamespace legacy {{ struct N {{ int n; }}; \
         template<class T> {kind} int hv(T) {{ return 9; }} \
         template<class T> {kind} int look(T t) {{ return hv(t); }} }}\n\
         // apart\n// apart\nnamespace legacy {{ extern \"C\" {kind} int hv(N); }}\n\
         // apart\n// apart\n\
         #define BODY extern \"C\" {kind} int hv(N a) {{ return a.n; }}\n\
         namespace legacy {{ extern \"C++\" {{ using namespace detail; BODY }} }}\n{user}"
    )
}

fn right_with_gcc(name: &str, kind: &str, user: &str) {
    let Some(gcc) = oracle::find_subject(&["g++", "g++-14"]) else {
        eprintln!("SKIP {name}: no g++ on PATH");
        return;
    };
    let b = source(kind, user);
    for standard in ["c++17", "c++20", "c++23"] {
        for (mode, options) in
            [("ordinary", &[][..]), ("one", LADDERS), ("two", &["--site-ladders", "--passes", "2"])]
        {
            let tag = format!("wp574-{name}-{standard}-{mode}");
            let files = [("b.cpp", b.as_str()), ("dep/dep.h", DEP)];
            let run = migrate_at(standard, &tag, MAIN, &files, STAY_F, options, None);
            assert_eq!(run.code, 4, "{tag}");
            let src = run.root.join("src");
            let build = || {
                let program = run.root.join("gcc-prog");
                let mut build = gcc.command();
                build.env("PATH", std::env::var_os("PATH").unwrap()).env("TMPDIR", &*run.root);
                build.arg(format!("-std={standard}")).arg("-w").arg("-I").arg(&src);
                build.args([src.join("m.cpp"), src.join("b.cpp")]).arg("-o").arg(&program);
                let out = build.output().unwrap();
                if !out.status.success() {
                    return Err(String::from_utf8_lossy(&out.stderr).into_owned());
                }
                Ok(proc::program(program).status().unwrap().code().unwrap())
            };
            assert_eq!(build(), Ok(4), "{tag}: the sources");
            if !run.patch.is_empty() {
                let mut patch = proc::tool("patch");
                patch.args(["-s", "-p0", "-d"]).arg(&src);
                let status = patch.arg("-i").arg(run.root.join("final.patch")).status();
                assert!(status.unwrap().success(), "{tag}: {}", run.patch);
            }
            assert_eq!(build(), Ok(4), "{tag}: the image\n{}", run.patch);
        }
    }
}

/// The failed constant expression drops a candidate, and the program returns 2.
#[test]
fn wp574_a_tie_must_not_part_a_constexpr_function_with_c_linkage() {
    let pick = "template<class T, int V = legacy::look(T{4})> int pick(int) { return 4; }\n\
        template<class T> int pick(...) { return 2; }\n\
        int g() { return pick<legacy::N>(0); }\n";
    right_with_gcc("c-linkage-constexpr", "constexpr", pick);
}

/// GCC does not link the image.
#[test]
fn wp574_a_tie_must_not_part_an_inline_function_with_c_linkage() {
    let user = "int g() { return legacy::look(legacy::N{4}); }\n";
    right_with_gcc("c-linkage-inline", "inline", user);
}
