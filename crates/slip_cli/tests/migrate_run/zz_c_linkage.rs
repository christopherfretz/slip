//! Review probes for the change that makes a C-linkage entity of an unnamed
//! namespace one unit for every file that declares it.
use super::unplanned_reader::{apply, value_of};
use super::wp438_judge::run_to_end;
use super::*;

const ENGINE: &[&str] = &[
    "--closed-world",
    "--placement-assumptions",
    "--judged-control",
    "--max-rounds",
    "12",
    "--unlisted-readonly",
];

fn run(
    name: &str,
    standard: &str,
    policy: &str,
    main: &str,
    files: &[(&str, &str)],
) -> (case_scratch::Scratch, i32, String, String) {
    let version = standard.rsplit('+').next().unwrap();
    let root = test_root(&format!("zz-c-linkage-{name}-{version}"));
    let parse = (ENGINE, standard);
    let (code, said, summary) = run_to_end(&root, "", main, policy, files, parse, |_| ());
    let stop = get_str(&summary, "stop_reason").unwrap().to_string();
    (root, code, stop, said)
}

const DEFINITION: &str = "extern \"C\" int cn_(int x) { return x; }\n";
const HEADER: &str =
    "#pragma once\nnamespace legacy::proj {\nnamespace {\nextern \"C\" { int cn_(int); }\n}\n\
                      inline int via() { return cn_(3); }\n}\n";

/// One of two sources declares the C function at global scope before it reads
/// the header. The merge base publishes this program.
#[test]
fn zz_one_reader_declares_the_c_function_first() {
    let main = "#include \"h.h\"\nnamespace legacy::proj { int of_b(); int run() { return via() + of_b() - 3; } }\n\
                int main() { return legacy::proj::run(); }\n";
    let b = "extern \"C\" int cn_(int);\n#include \"h.h\"\nnamespace legacy::proj { int of_b() { return via(); } }\n";
    let files = [("h.h", HEADER), ("b.cpp", b), ("c.cpp", DEFINITION)];
    for standard in ["c++17", "gnu++23"] {
        let (root, code, stop, said) = run("first", standard, "", main, &files);
        assert_eq!((code, stop.as_str()), (0, "refusal_free"), "{standard}: {said}");
        apply(&root);
        let units = ["m.cpp", "b.cpp", "c.cpp"];
        assert_eq!(value_of(&root, "src", &units, standard), 3, "{standard}");
    }
}

/// A `static` function of an unnamed namespace that the policy keeps gives its
/// moving caller no path: the run ends as at the merge base.
#[test]
fn zz_a_local_function_that_stays_gives_its_caller_no_path() {
    let main = "namespace legacy::proj { namespace { static int helper(int x) { return x; } \
                int use() { return helper(3); } } int run() { return use(); } }\n\
                int main() { return legacy::proj::run(); }\n";
    let policy = "stay legacy::proj::(anonymous namespace)::helper(int)\n";
    for standard in ["c++17", "gnu++23"] {
        let (_root, code, stop, said) = run("local", standard, policy, main, &[]);
        assert_eq!((code, stop.as_str()), (1, "conflicts"), "{standard}: {said}");
    }
}

/// A name of a namespace outside the root, found through an unnamed namespace,
/// gets no path: only a name of a namespace that stays under the root does.
/// This turns when the condition on the side is taken out.
#[test]
fn zz_an_outside_name_through_an_unnamed_namespace_gets_no_path() {
    let main = "namespace { namespace a { extern \"C\" int cn_(int); } }\n\
                namespace acme::a { inline int cn_(int) { return 7; } }\n\
                namespace legacy::proj { int run() { return a::cn_(3); } }\n\
                extern \"C\" int cn_(int x) { return x; }\n\
                int main() { return legacy::proj::run(); }\n";
    for standard in ["c++17", "gnu++23"] {
        let (_root, code, stop, said) = run("outside", standard, "", main, &[]);
        assert_eq!((code, stop.as_str()), (1, "conflicts"), "{standard}: {said}");
    }
}
