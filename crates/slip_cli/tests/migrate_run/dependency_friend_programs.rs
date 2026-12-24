//! Programs with one friend of a dependency each, beside `dependency_friends`:
//! in one file together, the class of one form hides what becomes of another.
//! `migrate` builds and runs the sources and the image with Clang and GCC.
use super::dependency_friends::{
    MODES, OTHER_IMAGE, STANDARDS, assert_class_stays, assert_writes, migrate_expecting,
};
use super::wp463_ladders::rows;
use super::*;

/// What becomes of a program in one mode.
#[derive(Clone, Copy)]
pub(super) enum End {
    /// The class moves and its friend is written like this.
    Moves(&'static str),
    /// The class stays and the other file is published.
    Stays,
    /// The class stays with this text and its base in the same file moves.
    StaysAlone(&'static str),
    /// Nothing is published, and the run ends for this reason.
    Nothing(&'static str),
}
use End::{Moves, Nothing, Stays, StaysAlone};

pub(super) type Files<'a> = &'a [(&'a str, &'a str)];

/// Runs one program in each mode. `ends` are those of `--judged-control`, of
/// `--site-ladders` and of the ordinary run.
pub(super) fn check(
    standard: &str,
    tag: &str,
    dep: &str,
    main: &str,
    files: Files<'_>,
    ends: [End; 3],
) {
    check_main(standard, tag, dep, &format!("#include \"dep/dep.h\"\n{main}"), files, ends);
}

/// As `check`, with the whole text of `m.cpp`.
fn check_main(standard: &str, tag: &str, dep: &str, main: &str, files: Files<'_>, ends: [End; 3]) {
    for (options, end) in MODES.into_iter().zip(ends) {
        let tag = &format!("one-{tag}");
        let exit = i32::from(matches!(end, Nothing("fold_error")));
        let run = migrate_expecting(standard, tag, dep, main, files, (options, exit));
        match end {
            Moves(friend) | StaysAlone(friend) => {
                assert_writes(&run, tag, &[OTHER_IMAGE]);
                let written = |l: &str| l.starts_with('+') && l.contains(friend);
                assert!(run.patch.lines().any(written), "{tag} {options:?}: {}", run.patch);
            }
            Stays => assert_class_stays(&run, tag),
            Nothing(stop) => {
                assert_eq!((run.stop(), &*run.patch), (stop, ""), "{tag} {options:?}");
            }
        }
    }
}

const C_FUNCTION: &str = "namespace legacy { extern \"C\" int cf(int); }\n";
const C_INLINE: &str = "namespace legacy { extern \"C\" inline int cf(int x) { return x; } }\n";
const C_CLASS: &str = "namespace legacy { class A { friend int cf(int); int v = 7; }; }\n";
const C_CALL: &str = "int main() { return sizeof(legacy::A) ? legacy::cf(7) : 0; }\n";
const CLASS: &str = "namespace legacy { class A { friend int g(); int v = 7; }; }\n";
const CALL: &str = "int main() { return sizeof(legacy::A) ? legacy::g() : 0; }\n";
const INLINE: &str = "namespace legacy { inline int g() { return 7; } }\n";

/// An owned file defines the befriended C function, and the definition reads
/// the member. It stays with the read-only declaration (WP-622). In `acme` it
/// would be the same function for Clang, but not for GCC 13 and 14: they give
/// `acme::cf` no access to the member, and do not build the image.
#[test]
fn the_definition_of_a_befriended_c_function_reads_the_member() {
    let block = "namespace legacy { extern \"C\" int cf(int) { return A{}.v; } }\n";
    let qualified = "int legacy::cf(int) { return A{}.v; }\n";
    let written = &C_CLASS.replace("int cf", "int legacy::cf");
    let owned = &format!("{C_FUNCTION}{C_CLASS}");
    for (tag, class, definition) in [
        ("c-block", C_CLASS, block),
        ("c-qualified", C_CLASS, qualified),
        ("c-written", written, block),
        ("c-written-qualified", written, qualified),
        ("c-declared", owned, qualified),
    ] {
        let main = format!("{class}{definition}{C_CALL}");
        for standard in STANDARDS {
            check(standard, tag, C_FUNCTION, &main, &[], [Moves("friend int legacy::cf(int);"); 3]);
        }
    }
}

/// The same, where the definition asks whether it has access: without it the
/// program builds and returns 9.
#[test]
fn the_definition_of_a_befriended_c_function_keeps_its_answer() {
    let main = format!(
        "{C_CLASS}namespace legacy {{ extern \"C\" int cf(int) {{ return [](auto a) {{ \
         if constexpr (requires {{ a.v; }}) return a.v; else return 9; }}(A{{}}); }} }}\n{C_CALL}"
    );
    for standard in ["c++20", "c++23"] {
        let ends = [Moves("friend int legacy::cf(int);"); 3];
        check(standard, "c-answer", C_FUNCTION, &main, &[], ends);
    }
}

/// The class in a header and the definition in another file.
#[test]
fn a_befriended_c_function_defined_in_another_file_reads_the_member() {
    let header = format!("#pragma once\n#include \"dep/dep.h\"\n{C_CLASS}");
    let definition =
        "#include \"a.h\"\nnamespace legacy { extern \"C\" int cf(int) { return A{}.v; } }\n";
    let main = format!("#include \"a.h\"\n{C_CALL}");
    for standard in STANDARDS {
        let files = [("a.h", &*header), ("d.cpp", definition)];
        let ends = [Moves("friend int legacy::cf(int);"); 3];
        check(standard, "c-file", C_FUNCTION, &main, &files, ends);
    }
}

/// No file of the run defines the befriended C function: it is in a library.
/// Owned code calls it, so its declaration is a reason to stay, and the entity
/// needs its ownership row even though it has C language linkage (WP-622).
#[test]
fn a_befriended_c_function_of_a_library_keeps_its_declaration() {
    let dep = "namespace legacy { extern \"C\" int atoi(const char *); }\n";
    let main = "namespace legacy { class A { friend int atoi(const char *); int v = 7; }; }
int main() { return sizeof(legacy::A) ? legacy::atoi(\"7\") : 0; }
";
    for standard in STANDARDS {
        let ends = [Moves("friend int legacy::atoi(const char *);"); 3];
        check(standard, "c-library", dep, main, &[], ends);
    }
}

/// The friend reads the member, from a class template and as a function that
/// returns a class of the dependency. `friend struct I<int>;` befriends one
/// specialization.
#[test]
fn the_friend_reads_the_member_of_the_moved_class() {
    let specialization = "namespace legacy { template <class T> struct I {
template <class U> static auto f(const U &u, int) -> decltype(u.v) { return u.v; }
template <class U> static int f(const U &, long) { return 9; }
}; }
";
    let programs = [
        (
            "template",
            "namespace legacy { int h(); }\n",
            "namespace legacy { template <class Q> class A { friend int h(); int v = 7; }; }
int legacy::h() { return legacy::A<int>{}.v; }
int main() { return legacy::h(); }
",
            "friend int legacy::h();",
        ),
        (
            "result",
            "namespace legacy { struct Result { int v; }; Result h(); }\n",
            "namespace legacy { class A { friend Result h(); int v = 7; }; }
legacy::Result legacy::h() { return {A{}.v}; }
int main() { return legacy::h().v; }
",
            " legacy::h();",
        ),
        (
            "specialization",
            specialization,
            "namespace legacy { class A { friend struct I<int>; int v = 7; }; }
int main() { return legacy::I<int>::f(legacy::A{}, 0); }
",
            "legacy::I<int>;",
        ),
    ];
    for (tag, dep, main, friend) in programs {
        for standard in STANDARDS {
            check(standard, tag, dep, main, &[], [Moves(friend); 3]);
        }
    }
}

/// Another scope only befriends the C function, which gives it no second name.
#[test]
fn a_c_function_that_another_scope_only_befriends_is_respelled() {
    let dep = format!(
        "{C_INLINE}namespace third {{ extern \"C\" {{ struct X {{ friend int cf(int); }}; }} }}\n"
    );
    let main = format!("{C_CLASS}{C_CALL}");
    for standard in STANDARDS {
        let ends = [Moves("friend int legacy::cf(int);"); 3];
        check(standard, "c-befriended", &dep, &main, &[], ends);
    }
}

/// A name from a macro body, a definition, a template definition and a name of
/// a namespace in an inline namespace take no path.
#[test]
fn each_friend_that_cannot_be_respelled_keeps_its_class_alone() {
    let inner = "namespace legacy { inline namespace v1 { namespace d { inline int g() { return 7; } } } }\n";
    let programs = [
        (
            "macro",
            INLINE,
            "#define BODY friend int g();
namespace legacy { class A { BODY int v = 7; }; }
int main() { return sizeof(legacy::A) ? legacy::g() : 0; }
",
        ),
        (
            "definition",
            "namespace legacy { int g(const void *); }\n",
            "namespace legacy { class A { friend int g(const void *) { return A{}.v; } int v = 7; }; }
int main() { return legacy::g(nullptr); }
",
        ),
        (
            "template-definition",
            "namespace legacy { template <class U> int g(U); }\n",
            "namespace legacy { class A { template <class U> friend int g(U) { return A{}.v; } int v = 7; }; }
int main() { return legacy::g(1); }
",
        ),
        (
            "inside-inline",
            inner,
            "namespace legacy { inline namespace v1 { namespace d { class A { friend int g(); int v = 7; }; } } }
int main() { return sizeof(legacy::d::A) ? legacy::d::g() : 0; }
",
        ),
    ];
    for (tag, dep, main) in programs {
        for standard in STANDARDS {
            check(standard, tag, dep, main, &[], [Stays; 3]);
        }
    }
}

/// `r.cpp` does not see the dependency's own declaration of the C function.
#[test]
fn a_c_function_that_one_reader_sees_without_the_dependency_keeps_its_class() {
    let header = format!(
        "extern \"C++\" {{ namespace legacy {{\nextern \"C\" int cf(int);\n{}\n}} }}\n",
        "class A { friend int cf(int); int v = 7; };"
    );
    let main = format!("#include \"a.h\"\n{C_CALL}");
    let reader = "#include \"a.h\"\nint r() { return sizeof(legacy::A); }\n";
    for standard in STANDARDS {
        let files = [("a.h", &*header), ("r.cpp", reader)];
        check(standard, "c-reader", C_INLINE, &main, &files, [Stays; 3]);
    }
}

/// An owned declaration of `g` that is no friend and in no opening of an owned
/// file ends the run, wherever the friend is and without a friend too.
#[test]
fn an_owned_declaration_outside_every_opening_is_an_error_beside_a_friend_too() {
    let include = "#include \"dep/wrap.h\"\n";
    let files =
        [("dep/wrap.h", "namespace legacy {\n#include \"y.h\"\n}\n"), ("y.h", "int g();\n")];
    for (tag, main) in [
        ("friend-first", format!("{CLASS}{include}{CALL}")),
        ("friend-last", format!("{include}{CLASS}{CALL}")),
        ("no-friend", format!("{include}int main() {{ return legacy::g(); }}\n")),
    ] {
        for standard in STANDARDS {
            check(standard, tag, INLINE, &main, &files, [Nothing("fold_error"); 3]);
        }
    }
}

/// [dcl.fct.default]/4 and [basic.def.odr]/1: neither friend is well-formed
/// beside the dependency's definition. The run ends with what the front end
/// says of it.
#[test]
fn an_ill_formed_friend_ends_the_run_with_the_front_ends_words() {
    let dep = "#pragma once\nnamespace legacy { inline int g(int x) { return x; } }\n";
    for (tag, friend, says) in [
        (
            "default",
            "int = 7);",
            "friend declaration specifying a default argument must be the only declaration",
        ),
        ("redefined", "int x) { return x; }", "redefinition of 'g'"),
    ] {
        let main = format!(
            "#include \"dep/dep.h\"\nnamespace legacy {{ class A {{ friend int g({friend} int v = 7; }}; }}\n\
             int main() {{ return legacy::g(7); }}\n"
        );
        for options in MODES {
            let root = test_root(&format!("dependency-friends-ill-{tag}{}", options.concat()));
            let files = [("dep/dep.h", dep)];
            let summary =
                wp438_judge::run_expecting(&root, "5", &main, "", &files, (options, 1), |_| {});
            let round = &rows(&summary, "rounds")[0];
            let error = get_str(round, "fold_error_detail").unwrap();
            assert!(error.ends_with(says), "{tag} {options:?}: {error}");
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            assert_eq!(patch, "", "{tag} {options:?}");
        }
    }
}

/// The dependency gives the C function a second name at file scope or in a
/// third namespace. The class stays, the rest is published.
#[test]
fn a_c_friend_that_has_a_name_in_another_scope_keeps_its_class() {
    for (tag, scope) in [
        ("c-also-file", "extern \"C\" int cf(int);\n"),
        ("c-also-third", "namespace third { extern \"C\" int cf(int); }\n"),
    ] {
        let dep = format!("{scope}{C_INLINE}");
        for standard in STANDARDS {
            check(standard, tag, &dep, &format!("{C_CLASS}{C_CALL}"), &[], [Stays; 3]);
        }
    }
}

/// A nearer `legacy` hides the old namespace from the friend, and only
/// `::legacy::cf` names the C function. The ordinary run has no such
/// candidate, nor have the site ladders for a nearer namespace.
#[test]
fn a_c_friend_behind_a_nearer_name_ends_no_run() {
    let near = format!(
        "{C_INLINE}namespace acme {{ namespace legacy {{ inline int cf(int) {{ return 9; }} }} }}\n"
    );
    let member = C_CLASS.replace("friend", "struct legacy { }; friend");
    let rooted = Moves("friend int ::legacy::cf(int);");
    for standard in STANDARDS {
        let main = format!("{C_CLASS}{C_CALL}");
        check(standard, "c-near", &near, &main, &[], [rooted, Stays, Stays]);
        let main = format!("{member}{C_CALL}");
        check(standard, "c-member", C_INLINE, &main, &[], [rooted, rooted, Stays]);
    }
}

/// Known limit: an owned file declares the C function at file scope, and the
/// class befriends it. `--judged-control` publishes nothing; before the rule
/// that a C function stays with its declarations it published the other file.
/// Without the friend everything moves.
#[test]
fn known_limit_a_c_friend_that_an_owned_file_declares_at_file_scope() {
    let main = format!("extern \"C\" int cf(int);\n{C_CLASS}{C_CALL}");
    let ends = [Nothing("rejected"), Stays, Stays];
    check("c++23", "c-owned-file-scope", C_INLINE, &main, &[], ends);
}

/// Known limit (WP-739): the header with the class declares the dependency's
/// template itself. A reader that sees the dependency's own declaration only
/// after the header and does not instantiate the template, or never sees it,
/// takes the template for the header's own. One such reader keeps the class
/// for the whole run, as before the rule. Without one the class moves.
#[test]
fn known_limit_a_friend_template_that_the_owned_header_declares_ahead() {
    let dep = "namespace legacy { template <class V> class Storage {
public: static int get() { return V().v; } }; }\n";
    let op = "#pragma once\nnamespace legacy { template <class V> class Storage;
class A { friend class Storage<A>; int v = 7; public: A() { } }; }\n";
    let after = "#include \"op.h\"\n#include \"dep/dep.h\"\n";
    let before = "#include \"dep/dep.h\"\n#include \"op.h\"\n";
    let used = "int main() { return legacy::Storage<legacy::A>::get(); }\n";
    let unused = "int main() { legacy::A a; (void)a; return 7; }\n";
    let reader = "#include \"op.h\"\nint second() { legacy::A a; (void)a; return 0; }\n";
    let moves = [Moves("friend class ::legacy::Storage<A>;"); 3];
    for standard in STANDARDS {
        for (tag, main, ends) in [
            ("ahead-after-used", format!("{after}{used}"), moves),
            ("ahead-before-unused", format!("{before}{unused}"), moves),
            ("ahead-after-unused", format!("{after}{unused}"), [Stays; 3]),
        ] {
            check_main(standard, tag, dep, &main, &[("op.h", op)], ends);
        }
        let files = [("op.h", op), ("b.cpp", reader)];
        let main = format!("{before}{used}");
        check_main(standard, "ahead-two-readers", dep, &main, &files, [Stays; 3]);
    }
}

/// The dependency declares the function at block scope alone, where no path
/// finds it: that is no declaration of a dependency that gives the friend a
/// path, and the class stays, with an owned declaration beside it too.
/// Known limit: the function has no verdict there, before and after, and the
/// judged control and the site ladders publish nothing.
#[test]
fn a_friend_that_the_dependency_declares_at_block_scope_keeps_its_class() {
    let dep = "namespace legacy { inline int call() { extern int g(); return g(); } }\n";
    let main = "int main() { return sizeof(legacy::A) ? legacy::call() : 0; }\n";
    let files = [("g.cpp", "namespace legacy { int g() { return 7; } }\n")];
    for standard in STANDARDS {
        let ends = [Nothing("rejected"), Nothing("reader_not_accepted"), Stays];
        check(standard, "block", dep, &format!("{CLASS}{main}"), &files, ends);
        let main = format!("namespace legacy {{ int g(); }}\n{CLASS}{main}");
        check(standard, "block-and-owned", dep, &main, &files, [Stays; 3]);
    }
}

/// What declares the function first decides: a function that is first declared
/// at block scope gets no verdict from the judge, so the class stays and the
/// rest is published. It is the same if an owned file has that declaration.
#[test]
fn a_friend_that_is_first_declared_at_block_scope_keeps_its_class() {
    let call = "inline int call() { int g(); return g(); }";
    let block = &*format!("namespace legacy {{ {call} int g(); }}\n");
    let defines = &*format!("namespace legacy {{ {call} inline int g() {{ return 7; }} }}\n");
    let c = &*format!("namespace legacy {{ extern \"C\" {{ {call} int g(); }} }}\n");
    let declares = "namespace legacy { int g(); }\n";
    let owned = &*format!("namespace legacy {{ {call} }}\n#include \"dep/dep.h\"\n");
    let include = "#include \"dep/dep.h\"\n";
    let reads = "int legacy::g() { return A{}.v; }\n";
    let returns = "int legacy::g() { return 7; }\n";
    let moves = Moves("friend int legacy::g();");
    for (tag, dep, before, definition, end) in [
        ("block-first", block, include, returns, Stays),
        ("block-first-reads", block, include, reads, Stays),
        ("block-first-defined", defines, include, "", Stays),
        ("block-first-c", c, include, reads, Stays),
        ("block-first-owned", declares, owned, returns, Stays),
        ("block-second", block, &format!("{declares}{include}"), returns, moves),
    ] {
        let main = format!(
            "{before}{CLASS}{definition}int main() {{ return sizeof(legacy::A) ? legacy::call() : 0; }}\n"
        );
        for standard in STANDARDS {
            check_main(standard, tag, dep, &main, &[], [end; 3]);
        }
    }
}

/// Known limit: `m.cpp` sees the declaration at block scope first and `r.cpp`
/// does not. The class stays for the sake of `m.cpp`, and `--judged-control`
/// and `--site-ladders` publish nothing, as before the friend's path if the
/// header declares the function too.
#[test]
fn known_limit_one_reader_with_the_declaration_at_block_scope_first() {
    let dep = "namespace legacy { inline int call() { int g(); return g(); } int g(); }\n";
    let header =
        format!("#pragma once\n#include \"dep/two.h\"\nnamespace legacy {{ int g(); }}\n{CLASS}");
    let reader = "#include \"a.h\"\nint r() { return sizeof(legacy::A) + legacy::g(); }\n";
    let main = "#include \"a.h\"
int legacy::g() { return 7; }
int main() { return sizeof(legacy::A) ? legacy::call() : 0; }
";
    let files = [
        ("a.h", &*header),
        ("dep/two.h", "#pragma once\nnamespace legacy { int g(); }\n"),
        ("r.cpp", reader),
    ];
    let ends = [Nothing("gate_rejected"), Nothing("verify_rejected"), Stays];
    for standard in STANDARDS {
        check(standard, "block-first-in-one", dep, main, &files, ends);
    }
}

/// Known limit: behind a nearer name `--judged-control` publishes nothing for a
/// friend function template, and for a friend function whose owned definition
/// reads the member itself. The error of the first path is at that read, not
/// at the friend, so `::legacy::cf` is not tried. Before the friend's path the
/// class of the function stayed there and the other file was published.
#[test]
fn known_limit_the_engine_publishes_nothing_for_a_friend_template_behind_a_nearer_name() {
    let value = "namespace legacy { template <class T> int g(const T &t) { return t.v; } }
namespace acme { namespace legacy { template <class T> int g(const T &) { return 9; } } }
";
    let class = "namespace legacy { struct R { int v; }; template <class T> R g(const T &t) { return {t.v}; } }
namespace acme { namespace legacy { template <class T> ::legacy::R g(const T &) { return {9}; } } }
";
    let ends = [Nothing("rejected"), Stays, Stays];
    for (tag, dep, result, read) in [("near", value, "int", ""), ("near-class", class, "R", ".v")] {
        let main = format!(
            "namespace legacy {{ class A {{ template <class T> friend {result} g(const T &); int v = 7; }}; }}\n\
             int main() {{ return ::legacy::g(::legacy::A{{}}){read}; }}\n"
        );
        check("c++23", tag, dep, &main, &[], ends);
    }
    for (tag, linkage) in [("near-c-read", "extern \"C\" "), ("near-read", "")] {
        let near = "namespace acme { namespace legacy { inline int cf(int) { return 9; } } }";
        let dep = format!("namespace legacy {{ {linkage}int cf(int); }}\n{near}\n");
        let definition =
            format!("namespace legacy {{ {linkage}int cf(int) {{ return A{{}}.v; }} }}");
        let main = format!("{C_CLASS}{definition}\nint main() {{ return ::legacy::cf(1); }}\n");
        for standard in STANDARDS {
            check(standard, tag, &dep, &main, &[], ends);
        }
    }
}

/// Known limit: `friend R ::legacy::g();` names `R::legacy`, so the path with a
/// leading `::` is no help where only that path finds the function: behind a
/// nearer `acme::legacy::g`, and beside a member `legacy` of the class or its
/// base. Before the friend's path the class stayed there and the other file was
/// published. With the result behind the name, or as a pointer, the class moves.
#[test]
fn known_limit_a_friend_that_returns_a_class_has_no_rooted_path() {
    let result = "namespace legacy { struct R { int v; }; R g(); }\n";
    let near = &*format!(
        "{result}namespace acme {{ namespace legacy {{ inline ::legacy::R g() {{ return {{9}}; }} }} }}\n"
    );
    let pointer = "namespace legacy { struct R { int v; }; R *g(); }
namespace acme { namespace legacy { ::legacy::R *g(); } }
";
    let plain = "class A { friend R g(); int v = 7; };";
    let member = "class A { struct legacy { }; friend R g(); int v = 7; };";
    let base = "struct B { struct legacy { }; }; class A : B { friend R g(); int v = 7; };";
    let trailing = "class A { friend auto g() -> R; int v = 7; };";
    let result_star = "class A { friend R *g(); int v = 7; };";
    let returns = "::legacy::R legacy::g() { return {7}; }";
    let reads = "::legacy::R legacy::g() { return {A{}.v}; }";
    let star_body = "::legacy::R *legacy::g() { static R r{7}; return &r; }";
    let nearer = [Nothing("rejected"), Stays, Stays];
    let hidden = [Nothing("rejected"), Nothing("unattributed_ownership"), Stays];
    let alone = StaysAlone("class A : ::acme::B { friend R g();");
    for (tag, dep, class, definition, read, ends) in [
        ("class-near", near, plain, returns, ".v", nearer),
        ("class-near-read", near, plain, reads, ".v", nearer),
        ("class-member", result, member, returns, ".v", hidden),
        ("class-member-read", result, member, reads, ".v", nearer),
        ("class-base", result, base, returns, ".v", [hidden[0], hidden[1], alone]),
        (
            "class-trailing",
            near,
            trailing,
            returns,
            ".v",
            [Moves("auto ::legacy::g()"), Stays, Stays],
        ),
        (
            "class-pointer",
            pointer,
            result_star,
            star_body,
            "->v",
            [Moves("*::legacy::g()"), Stays, Stays],
        ),
    ] {
        let main = format!(
            "namespace legacy {{ {class} }}\n{definition}\n\
             int main() {{ return sizeof(legacy::A) ? ::legacy::g(){read} : 0; }}\n"
        );
        for standard in STANDARDS {
            check(standard, tag, dep, &main, &[], ends);
        }
    }
}

/// Known limit: a member type `legacy` with a `g` of its own acts as a nearer
/// name. If the owned definition reads the member, `--judged-control` publishes
/// nothing. The other modes keep the class. If `legacy` is a member of the base,
/// they moved the base alone before the friend's path, and now they do so only
/// if the definition does not read the member.
#[test]
fn known_limit_a_friend_beside_a_member_type_with_its_own_function() {
    let own =
        "class A { struct legacy { static int g() { return 9; } }; friend int g(); int v = 7; };";
    let base = "struct B { struct legacy { static int g() { return 9; } }; };
class A : B { friend int g(); int v = 7; };";
    let returns = "int legacy::g() { return 7; }";
    let reads = "int legacy::g() { return A{}.v; }";
    let moves = Moves("friend int ::legacy::g();");
    let alone = StaysAlone("class A : ::acme::B { friend int g();");
    for (tag, class, definition, ends) in [
        ("own", own, returns, [moves, Stays, Stays]),
        ("own-read", own, reads, [Nothing("rejected"), Stays, Stays]),
        ("base", base, returns, [moves, alone, alone]),
        ("base-read", base, reads, [Nothing("rejected"), Stays, Stays]),
    ] {
        let tag = format!("type-{tag}");
        let main = format!(
            "namespace legacy {{ {class} }}\n{definition}\n\
             int main() {{ return sizeof(legacy::A) ? ::legacy::g() : 0; }}\n"
        );
        for standard in STANDARDS {
            check(standard, &tag, "namespace legacy { int g(); }\n", &main, &[], ends);
        }
    }
}

/// Known limit: as `known_limit_a_c_function_defined_at_file_scope_beside_the_friend`,
/// with the class in a header and the definition in another file. Without the
/// friend's path no mode had a plan.
#[test]
fn known_limit_a_c_function_defined_at_file_scope_in_another_file() {
    let header = format!("#pragma once\n#include \"dep/dep.h\"\n{C_CLASS}");
    let main = format!("#include \"a.h\"\n{C_CALL}");
    let files = [
        ("a.h", &*header),
        ("d.cpp", "#include \"a.h\"\nextern \"C\" int cf(int x) { return x; }\n"),
    ];
    check("c++23", "c-file-scope", C_FUNCTION, &main, &files, [Nothing("rejected"), Stays, Stays]);
}
