//! WP-783 (`spec/verify.md` §2.1). A using-declaration at namespace scope that
//! a read-only macro writes in an owned namespace is a member of that
//! namespace. That says where the declaration belongs. What it means in the
//! image is compared as before.
//!
//! Each case is an image written by hand. Clang, and GCC 13 where it is
//! installed, build both sides at C++17 and C++23 and return these values.
use std::fs;

use super::{case_scratch::Scratch, common, oracle, path_str, proc, run};

const LIB: &str = "#pragma once\nnamespace lib { inline int q(long) { return 1; } }\n";
const USE_Q: &str = "#define USE() using ::lib::q;\n";
const USE_BITS: &str = "#define USE() using bits::q;\n";
const NINE: &str = "namespace acme { inline int q(int) { return 9; } }\n";
const BITS_NINE: &str = "namespace acme { namespace bits { inline int q(int) { return 9; } } }\n";

struct Image {
    name: &'static str,
    /// What the read-only header has.
    dep: [&'static str; 3],
    /// The owned file after its `#include`, `@` for the moved name.
    body: [&'static str; 2],
    /// What the program returns before and after.
    values: [i32; 2],
}

const GO: &str = "namespace @ { USE() inline int go() { return q(1); } }
int main() { return @::go(); }\n";
const NESTED: &str = "namespace @ { namespace n { USE() inline int go() { return q(1); } } }
int main() { return @::n::go(); }\n";
const LINKAGE: &str = "namespace @ { extern \"C++\" { USE() } inline int go() { return q(1); } }
int main() { return @::go(); }\n";
const GLOBAL: &str = "namespace bits { inline int q(long) { return 1; } }
namespace @ { USE() inline int go() { return q(1); } }
int main() { return @::go(); }\n";
const OWN: &str = "namespace @ { namespace bits { inline int q(long) { return 1; } }
USE() inline int go() { return q(1); } }
int main() { return @::go(); }\n";
const LATE: &str = "namespace @ { inline int q(...) { return 5; }
inline int go() { return q(1L); } USE() }
int main() { return @::go(); }\n";
const EARLY: &str = "namespace @ { inline int q(...) { return 5; } USE()
inline int go() { return q(1L); } }
int main() { return @::go(); }\n";

const RIGHT: [Image; 6] = [
    Image { name: "plain", dep: [LIB, USE_Q, ""], body: [GO; 2], values: [1; 2] },
    Image {
        name: "repeated",
        dep: [LIB, USE_Q, "namespace acme { USE() }\n"],
        body: [GO; 2],
        values: [1; 2],
    },
    Image { name: "nested", dep: [LIB, USE_Q, ""], body: [NESTED; 2], values: [1; 2] },
    Image {
        name: "nested-repeated",
        dep: [LIB, USE_Q, "namespace acme { namespace n { USE() } }\n"],
        body: [NESTED; 2],
        values: [1; 2],
    },
    Image { name: "linkage-block", dep: [LIB, USE_Q, ""], body: [LINKAGE; 2], values: [1; 2] },
    Image { name: "relative", dep: [LIB, USE_BITS, ""], body: [OWN; 2], values: [1; 2] },
];

const WRONG: [Image; 5] = [
    Image { name: "overload", dep: [LIB, USE_Q, NINE], body: [GO; 2], values: [1, 9] },
    Image {
        name: "nested-overload",
        dep: [LIB, USE_Q, "namespace acme { namespace n { inline int q(int) { return 9; } } }\n"],
        body: [NESTED; 2],
        values: [1, 9],
    },
    // In `acme` the name `bits` of the macro's body is another namespace.
    Image {
        name: "relative-other",
        dep: [LIB, USE_BITS, BITS_NINE],
        body: [GLOBAL; 2],
        values: [1, 9],
    },
    // It is the same namespace with one function more.
    Image {
        name: "relative-more",
        dep: [LIB, USE_BITS, BITS_NINE],
        body: [OWN; 2],
        values: [1, 9],
    },
    Image { name: "order", dep: [LIB, USE_Q, ""], body: [LATE, EARLY], values: [5, 1] },
];

/// The findings of `slip verify` for the image, as `(kind, name)`.
fn findings(case: &Image, standard: &str) -> Vec<(String, String)> {
    let work = Scratch::from_root(common::work_root, &format!("wp783-{}-{standard}", case.name))
        .unwrap()
        .canonicalized()
        .unwrap();
    for (n, (side, name)) in [("pre", "legacy"), ("post", "acme")].into_iter().enumerate() {
        let root = work.join(side);
        fs::create_dir_all(root.join("dep")).unwrap();
        fs::write(root.join("dep/r.h"), case.dep.concat()).unwrap();
        let text = format!("#include \"dep/r.h\"\n{}", case.body[n].replace('@', name));
        fs::write(root.join("a.cpp"), text).unwrap();
        let gcc = oracle::find_subject(&["g++-13"]).map(|gcc| {
            let mut command = gcc.command();
            command.env("PATH", std::env::var_os("PATH").unwrap());
            command
        });
        for mut compiler in [oracle::oracle().link()].into_iter().chain(gcc) {
            let program = root.join("prog");
            compiler.args([&format!("-std={standard}"), "-w"]).arg(root.join("a.cpp"));
            let out = compiler.arg("-o").arg(&program).output().unwrap();
            assert!(out.status.success(), "{}: {out:?}", case.name);
            let code = proc::program(&program).status().unwrap().code();
            assert_eq!(code, Some(case.values[n]), "{} {side} {compiler:?}", case.name);
        }
    }
    fs::write(work.join("std"), standard).unwrap();
    fs::write(work.join("rule"), "relocate legacy => :: acme\n").unwrap();
    let result = run(path_str(&work), &work);
    assert!(result.refused.is_empty() && result.declare_error.is_none(), "{result:?}");
    assert_eq!(result.accepted(), result.findings.is_empty(), "{}: {result:?}", case.name);
    result.findings
}

#[test]
fn wp783_a_using_declaration_from_a_read_only_macro_moves_with_its_namespace() {
    for standard in ["c++17", "c++23"] {
        for case in &RIGHT {
            assert_eq!(findings(case, standard), [], "{} {standard}", case.name);
        }
    }
}

/// STAYS REFUSED: the function that calls through the name differs.
#[test]
fn wp783_an_image_in_which_the_name_means_something_else_is_refused() {
    for standard in ["c++17", "c++23"] {
        for case in &WRONG {
            let rows = findings(case, standard);
            let changed =
                |(kind, name): &(String, String)| kind == "changed" && name.contains("go()");
            assert!(rows.iter().any(changed), "{} {standard}: {rows:?}", case.name);
        }
    }
}

/// Runs `slip verify` at C++17 on `files`, each a name and its text before and
/// after, under `rule`.
fn image(tag: &str, rule: &str, files: &[(&str, &str, &str)]) -> super::Run {
    let work = Scratch::from_root(common::work_root, tag).unwrap().canonicalized().unwrap();
    for (name, pre, post) in files {
        for (side, text) in [("pre", pre), ("post", post)] {
            let path = work.join(side).join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }
    fs::write(work.join("std"), "c++17\n").unwrap();
    fs::write(work.join("rule"), rule).unwrap();
    run(path_str(&work), &work)
}

/// A read-only header includes the owned file that has `namespace legacy { USE() }`,
/// and the image leaves that file as it was. The line for the shadow says nothing of
/// the using-declaration, so the rule is stale for it. Without the condition in
/// `Walk::only_by_inclusion` this image was verified.
#[test]
fn wp783_a_using_declaration_left_behind_by_inclusion_is_stale() {
    let dep = [LIB, USE_Q].concat();
    let wrap = "#pragma once\n#include \"d.h\"\n#include \"../inc/l.h\"\n";
    let left = "#pragma once\nnamespace legacy { USE() }\n";
    let main = "#include \"dep/w.h\"\nnamespace legacy { inline int go() { return 3; } }\n\
                int main() { return legacy::go(); }\n";
    let moved = main.replace("legacy", "acme");
    let files = [
        ("dep/d.h", &*dep, &*dep),
        ("dep/w.h", wrap, wrap),
        ("inc/l.h", left, left),
        ("m.cpp", main, &*moved),
    ];
    let shadow = "relocate legacy => :: acme\nkept legacy::<shadow lib::q(long)>\n";
    let result = image("wp783-left", shadow, &files);
    assert!(result.refused.is_empty() && result.declare_error.is_none(), "{result:?}");
    assert_eq!(result.verdict, "not_verified", "{result:?}");
    // With a line for it too, the same image is verified.
    let both = format!("{shadow}kept legacy::<using ::lib::q>\n");
    let result = image("wp783-left-both", &both, &files);
    assert!(result.accepted(), "{result:?}");
}

/// The translation unit is a namespace scope too. `USE()` at global scope is owned, so
/// `declare` does not call it an entity of the dependency.
#[test]
fn wp783_a_using_declaration_at_global_scope_is_owned() {
    let dep = [LIB, USE_Q].concat();
    let main = "#include \"dep/d.h\"\nUSE()\nnamespace legacy { inline int go() { return q(1); } }\n\
                int main() { return legacy::go(); }\n";
    let moved = main.replace("legacy", "acme");
    let rule = "relocate legacy => :: acme\nexisting <using ::lib::q>\n";
    let files = [("dep/d.h", &*dep, &*dep), ("m.cpp", main, &*moved)];
    let result = image("wp783-global", rule, &files);
    let error = result.declare_error.expect("the line is refused");
    assert_eq!(error, "refused: existing <using ::lib::q>");
}
