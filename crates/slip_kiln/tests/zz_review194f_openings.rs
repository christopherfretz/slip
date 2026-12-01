//! Review 194f, Q1: attacks on `written_inline`'s premises. Prints one line per
//! shape: the answers in declaration order and the error count.

use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::openings::{WrittenInline, written_inline};
use slip_kiln::snippet::{self, Snippet};

fn answers(files: &[(&str, &str)], name: &str) -> (Vec<WrittenInline>, u32) {
    let snip = Snippet { files, main: "main.cpp", include: &[], std: "c++20" };
    snippet::parse(&snip, |p| {
        let ast: &Ast = p.ast;
        let ds: Vec<DeclId> = ast
            .decls
            .ids()
            .filter(|&d| ast.decls.get(d).kind() == DeclKind::Namespace)
            .filter(|&d| {
                let mut s = String::new();
                ast.write_decl_name(d, false, &mut s);
                s == name
            })
            .collect();
        (ds.into_iter().map(|d| written_inline(ast, d)).collect(), p.errors)
    })
    .unwrap()
}

#[test]
fn zz_q1_premises() {
    let cases: &[(&str, &[(&str, &str)], &str)] = &[
        // two files, include order a then b: Inline, Unknown
        ("two-files-a-first", &[("a.h", "namespace o { inline namespace v { int x; } }\n"), ("b.h", "namespace o { namespace v { int y; } }\n"), ("main.cpp", "#include \"a.h\"\n#include \"b.h\"\n")], "v"),
        // order b then a: b's plain opening first, a's inline extension: error
        ("two-files-b-first", &[("a.h", "namespace o { inline namespace v { int x; } }\n"), ("b.h", "namespace o { namespace v { int y; } }\n"), ("main.cpp", "#include \"b.h\"\n#include \"a.h\"\n")], "v"),
        // header included in one TU only: b.h alone -> Plain
        ("b-only", &[("b.h", "namespace o { namespace v { int y; } }\n"), ("main.cpp", "#include \"b.h\"\n")], "v"),
        // macro opening, first declaration
        ("macro-first", &[("main.cpp", "#define OPEN inline namespace v {\nnamespace o { OPEN int x; } }\nnamespace o { namespace v { int y; } }\n")], "v"),
        // `inline` from a macro of its own
        ("macro-inl-kw", &[("main.cpp", "#define INL inline\nnamespace o { INL namespace v { int x; } }\nnamespace o { INL namespace v { int y; } }\n")], "v"),
        // nested form with a macro for the whole name
        ("macro-nested", &[("main.cpp", "#define NS o::inline v\nnamespace NS { int x; }\nnamespace o::v { int y; }\n")], "v"),
        // a::inline b after plain a { inline namespace b }
        ("nested-after", &[("main.cpp", "namespace a { inline namespace b { int x; } }\nnamespace a::inline b { int y; }\nnamespace a::b::c { int z; }\n")], "b"),
        // a::inline b::c, c new and plain
        ("nested-c", &[("main.cpp", "namespace a::inline b::c { int x; }\nnamespace a::b::inline c { int y; }\n")], "c"),
        // first declared inline in a dependency header
        ("dep-first", &[("dep/d.h", "#pragma once\nnamespace legacy { inline namespace v1 { int s(); } }\n"), ("b.h", "namespace legacy { inline namespace v1 { int m(); } }\n"), ("main.cpp", "#include \"dep/d.h\"\n#include \"b.h\"\n")], "v1"),
        // reopening found through an inline namespace set
        ("inline-set-extends", &[("main.cpp", "namespace o { inline namespace i { inline namespace v { int x; } } namespace v { int y; } }\n")], "v"),
        // the reverse: plain in the inline set, `inline` reopening in o (clang: error)
        ("inline-set-reverse", &[("main.cpp", "namespace o { inline namespace i { namespace v { int x; } } inline namespace v { int y; } }\n")], "v"),
        // anonymous inline namespace reopened
        ("anon", &[("main.cpp", "namespace o { inline namespace { int x; } namespace { int y; } }\n")], ""),
        // extern "C++" around the first declaration
        ("extern-cxx", &[("main.cpp", "extern \"C++\" { namespace o { inline namespace v { int x; } } }\nnamespace o { namespace v { int y; } }\n")], "v"),
        // clang's libstdc++ __atomic hack shape (not a system header here)
        ("atomic-hack", &[("main.cpp", "namespace std { namespace __atomic0 { int x; } inline namespace __atomic0 { int y; } }\n")], "__atomic0"),
        // libc++'s shape
        ("libcxx", &[("main.cpp", "#define _LIBCPP_ABI_NAMESPACE __1\n#define B namespace std { inline namespace _LIBCPP_ABI_NAMESPACE {\n#define E } }\nB int x; E\nB int y; E\n")], "__1"),
    ];
    for (tag, files, name) in cases {
        let (a, e) = answers(files, name);
        eprintln!("ZZQ1|{tag}|{a:?}|errors={e}");
    }
}
