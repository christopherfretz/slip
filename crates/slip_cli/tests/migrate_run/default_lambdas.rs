//! WP-727. A function with C language linkage has the default arguments of each
//! namespace that declares it, and a call names the one that it takes
//! (`spec/digest-kinds.md` §7 "Shared nodes").
use super::argument_texts::{Files, by_gcc, image};
use super::wp571_split::{LADDERS, Run, migrate_at};
use super::*;

/// `main` calls `two::pick`. `declared` is the two declarations of `pick`, in
/// their order. Only `legacy::user` moves, which has nothing to do with the
/// call.
fn migrate(standard: &str, tag: &str, declared: [&str; 2], options: &[&str]) -> Run {
    let [first, second] = declared;
    let main = format!(
        "#include \"dep/dep.h\"
{first}
{second}
extern \"C\" int pick(int, int b) {{ return b; }}
namespace legacy {{ int user() {{ return 2; }} }}
int main() {{ return two::pick(0) + legacy::user(); }}
"
    );
    let dep = "#pragma once\nnamespace legacy { int a(); }\n";
    let tag = format!("default-lambdas-{tag}-{standard}{}", options.concat());
    let run = migrate_at(standard, &tag, &main, &[("dep/dep.h", dep)], "", options, None);
    let files: Files = vec![("dep/dep.h", dep.into()), ("m.cpp", main)];
    assert_eq!((run.code, by_gcc(&run.root, standard, &files)), (7, 7), "{tag}");
    if !run.patch.is_empty() {
        assert_eq!(by_gcc(&run.root, standard, &image(&run, &files)), 7, "{tag}: {}", run.patch);
    }
    run
}

/// A known loss: the call takes the second default, which holds a
/// lambda-expression. The unit of `pick` writes the first default, so nothing
/// numbers the closure type, and `main` is `indeterminate` in every image
/// (`undeclared_local`). `--judged-control` and `--site-ladders` then refuse
/// the reader, although the move is right and does not touch the call. The
/// ordinary run publishes it. Where the call takes a lambda in the first
/// default, or a second default without one, all three publish.
#[test]
fn known_loss_a_call_that_takes_a_second_default_with_a_lambda_refuses_its_reader() {
    const OTHER: &str = "namespace one { extern \"C\" int pick(int, int = 9); }";
    const PLAIN: &str = "namespace two { extern \"C\" int pick(int, int = 5); }";
    const LAMBDA: &str = "namespace two { extern \"C\" int pick(int, int = [] { return 5; }()); }";
    for standard in ["c++17", "c++20", "c++23"] {
        for (options, stop) in [
            (&["--judged-control"][..], "rejected"),
            (LADDERS, "reader_not_accepted"),
            (&[], "refusal_free"),
        ] {
            let run = migrate(standard, "second", [OTHER, LAMBDA], options);
            assert_eq!(run.stop(), stop, "{standard}: {:?}", run.summary);
            assert_eq!(run.patch.is_empty(), !options.is_empty(), "{standard} {options:?}");
        }
    }
    for standard in ["c++17", "c++20", "c++23"] {
        for options in [&["--judged-control"][..], LADDERS, &[]] {
            for (tag, defaults) in [("first", [LAMBDA, OTHER]), ("none", [OTHER, PLAIN])] {
                let run = migrate(standard, tag, defaults, options);
                assert_eq!(run.stop(), "refusal_free", "{standard} {tag}: {:?}", run.summary);
                assert!(run.patch.contains("namespace acme"), "{tag}: {}", run.patch);
            }
        }
    }
}
