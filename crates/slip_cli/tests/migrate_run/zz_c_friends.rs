//! Friends of a dependency's C functions. `migrate` builds and runs the sources
//! and the image with Clang and with every GCC of the host.
use super::*;

/// An owned file defines the C function in the old namespace. The definition
/// moves to `acme` while the friend names `legacy::cf`: GCC gives `acme::cf` no
/// access. The first image does not build with GCC, the second returns 9.
#[test]
fn zz_the_definition_of_a_befriended_c_function_keeps_its_access() {
    let dep = "namespace legacy { extern \"C\" int cf(int); }\n";
    let refused = "#include \"dep/dep.h\"
namespace legacy { class A { friend int cf(int); int v = 7; }; extern \"C\" int cf(int) { return A{}.v; } }
int main() { return sizeof(legacy::A) ? legacy::cf(7) : 0; }
";
    let value = "#include \"dep/dep.h\"
namespace legacy { class A { friend int cf(int); int v = 7; };
extern \"C\" int cf(int) { return [](auto a) { if constexpr (requires { a.v; }) return a.v; else return 9; }(A{}); } }
int main() { return sizeof(legacy::A) ? legacy::cf(7) : 0; }
";
    let mut wrong = vec![];
    for (tag, main) in [("c-refused", refused), ("c-value", value)] {
        for options in MODES {
            let run = std::panic::catch_unwind(|| migrate("c++20", tag, dep, main, &[], options));
            if run.is_err() {
                wrong.push((tag, options));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// The class cannot take the friend along. It stays and the other file is
/// published, as for a friend function of C++ linkage.
#[test]
fn zz_a_class_with_a_c_friend_that_cannot_move_does_not_end_the_run() {
    let main = "#include \"dep/dep.h\"
namespace legacy { class A { friend int cf(int); int v = 7; }; }
int main() { return sizeof(legacy::A) ? legacy::cf(7) : 0; }
";
    let own = "namespace legacy { extern \"C\" inline int cf(int x) { return x; } }\n";
    let shadowed = main.replace("friend", "struct legacy { }; friend");
    let cases = [
        ("c-file-scope", format!("extern \"C\" int cf(int);\n{own}"), main),
        ("c-third", format!("namespace third {{ extern \"C\" int cf(int); }}\n{own}"), main),
        (
            "c-nearer",
            format!(
                "{own}namespace acme {{ namespace legacy {{ inline int cf(int) {{ return 9; }} }} }}\n"
            ),
            main,
        ),
        ("c-shadowed", own.to_owned(), &shadowed),
    ];
    let mut ended = vec![];
    for (tag, dep, main) in &cases {
        for options in MODES {
            let run = std::panic::catch_unwind(|| migrate("c++20", tag, dep, main, &[], options));
            if !run.is_ok_and(|run| run.patch.contains(OTHER_IMAGE)) {
                ended.push((*tag, options));
            }
        }
    }
    assert!(ended.is_empty(), "{ended:?}");
}

/// Runs each program and lists those which do not publish `other.cpp`, or
/// which change `m.cpp` although its class cannot move.
fn not_kept(cases: &[(&str, &str, &str)]) -> Vec<(String, &'static [&'static str])> {
    let mut wrong = vec![];
    for (tag, dep, main) in cases {
        for options in MODES {
            let main = format!("#include \"dep/dep.h\"\n{main}");
            let run = std::panic::catch_unwind(|| {
                assert_class_stays(&migrate("c++20", tag, dep, &main, &[], options), tag);
            });
            if run.is_err() {
                wrong.push(((*tag).to_owned(), options));
            }
        }
    }
    wrong
}

/// One form for each program. In one file together, the class of one form keeps
/// that of another.
#[test]
fn zz_each_friend_that_cannot_be_respelled_keeps_its_class_alone() {
    let g = "namespace legacy { static int g() { return 7; } }\n";
    let int = "int main() { return sizeof(legacy::A) ? legacy::g() : 0; }\n";
    let body = format!(
        "#define BODY friend int g();\nnamespace legacy {{ class A {{ BODY int v = 7; }}; }}\n{int}"
    );
    let nested = "namespace legacy { inline namespace v1 { namespace d { inline int g() { return 7; } } } }\n";
    let wrong = not_kept(&[
        ("one-macro", g, &body),
        (
            "one-definition",
            "namespace legacy { int g(const void *); }\n",
            "namespace legacy { class A { friend int g(const void *) { return A{}.v; } int v = 7; }; }
int main() { return legacy::g(nullptr); }
",
        ),
        (
            "one-template-definition",
            "namespace legacy { template <class U> int g(U); }\n",
            "namespace legacy { class A { template <class U> friend int g(U) { return A{}.v; } int v = 7; }; }
int main() { return legacy::g(1); }
",
        ),
        (
            "one-nested-inline",
            nested,
            "namespace legacy { inline namespace v1 { namespace d { class A { friend int g(); int v = 7; }; } } }
int main() { return sizeof(legacy::d::A) ? legacy::d::g() : 0; }
",
        ),
    ]);
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// The dependency declares the function at block scope alone, where no path
/// finds it. `--judged-control` and `--site-ladders` publish nothing.
#[test]
fn zz_a_block_scope_declaration_of_the_dependency_gives_the_friend_no_path() {
    let dep = "namespace legacy { inline int call() { extern int g(); return g(); } }\nnamespace legacy { template <class T> struct Unused; }\n";
    let main = "#include \"dep/dep.h\"
namespace legacy { class A { friend int g(); int v = 7; }; }
int main() { return sizeof(legacy::A) ? legacy::call() : 0; }
";
    let files = [("g.cpp", "namespace legacy { int g() { return 7; } }\n")];
    let mut wrong = vec![];
    for options in MODES {
        let run =
            std::panic::catch_unwind(|| migrate("c++20", "block", dep, main, &files, options));
        if !run.is_ok_and(|run| run.patch.contains(OTHER_IMAGE)) {
            wrong.push(options);
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// Main publishes the other file here with `--judged-control`.
#[test]
fn zz_a_c_function_that_the_owned_file_declares_and_defines_does_not_end_the_engine() {
    let dep = "namespace legacy { extern \"C\" int cf(int); }\n";
    let main = "#include \"dep/dep.h\"
namespace legacy { extern \"C\" int cf(int); class A { friend int cf(int); int v = 7; }; }
int legacy::cf(int) { return A{}.v; }
int main() { return sizeof(legacy::A) ? legacy::cf(7) : 0; }
";
    let run = migrate("c++20", "c-declared", dep, main, &[], ENGINE);
    assert!(run.patch.contains(OTHER_IMAGE), "{:?}", run.stop());
}

/// An owned declaration of `g` that is no friend is in no opening of an owned
/// file. The completeness check has to answer the same whether the friend comes
/// before it or after it.
#[test]
fn zz_the_completeness_check_does_not_depend_on_the_order_of_the_friend() {
    let dep = "namespace legacy { inline int g() { return 7; } }\n";
    let class = "namespace legacy { class A { friend int g(); int v = 7; }; }\n";
    let wrap = "namespace legacy {\n#include \"y.h\"\n}\n";
    let end = "int main() { return sizeof(legacy::A) ? legacy::g() : 0; }\n";
    let published = ["friend-first", "friend-last"].map(|tag| {
        let include = "#include \"dep/wrap.h\"\n";
        let (one, two) = if tag == "friend-first" { (class, include) } else { (include, class) };
        let main = format!("#include \"dep/dep.h\"\n{one}{two}{end}");
        let files = [("dep/wrap.h", wrap), ("y.h", "int g();\n")];
        std::panic::catch_unwind(|| migrate("c++20", tag, dep, &main, &files, ENGINE)).is_ok()
    });
    assert_eq!(published[0], published[1]);
}

/// The other scope only befriends the function, which gives it no second name.
#[test]
fn zz_a_c_function_that_another_scope_only_befriends_is_respelled() {
    let dep = "namespace legacy { extern \"C\" inline int cf(int x) { return x; } }
namespace third { extern \"C\" { struct X { friend int cf(int); }; } }
";
    let main = "#include \"dep/dep.h\"
namespace legacy { class A { friend int cf(int); int v = 7; }; }
int main() { return sizeof(legacy::A) ? legacy::cf(7) : 0; }
";
    for options in MODES {
        let run = migrate("c++20", "c-befriended", dep, main, &[], options);
        assert!(run.patch.contains("friend int legacy::cf(int);"), "{options:?}: {}", run.patch);
    }
}

/// Without a friend, the owned declaration of `g` that no opening records is
/// still an error.
#[test]
fn zz_an_owned_declaration_outside_every_opening_is_still_an_error() {
    let dep = "namespace legacy { inline int g() { return 7; } }\n";
    let main = "#include \"dep/dep.h\"
#include \"dep/wrap.h\"
int main() { return legacy::g(); }
";
    let files =
        [("dep/wrap.h", "namespace legacy {\n#include \"y.h\"\n}\n"), ("y.h", "int g();\n")];
    let run =
        std::panic::catch_unwind(|| migrate("c++20", "unrecorded", dep, main, &files, ENGINE));
    assert!(run.is_err(), "{}", run.unwrap().patch);
}

/// `r.cpp` does not see the dependency's own declaration of the C function that
/// the class befriends.
#[test]
fn zz_a_c_function_that_one_reader_sees_without_the_dependency_keeps_its_class() {
    let dep = "namespace legacy { extern \"C\" inline int cf(int x) { return x; } }\n";
    let class = "extern \"C++\" { namespace legacy {
extern \"C\" int cf(int);
class A { friend int cf(int); int v = 7; };
} }
";
    let main = "#include \"dep/dep.h\"
#include \"a.h\"
int main() { return sizeof(legacy::A) ? legacy::cf(7) : 0; }
";
    let r = "#include \"a.h\"\nint r() { return sizeof(legacy::A); }\n";
    for options in MODES {
        let run = migrate("c++20", "c-reader", dep, main, &[("a.h", class), ("r.cpp", r)], options);
        assert_class_stays(&run, "c-reader");
    }
}
