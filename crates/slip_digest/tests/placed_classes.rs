//! A class that an elaborated type specifier first declares inside a statement
//! (`struct Q *p;`) is declared by that statement: it has a number and a stream
//! there (`spec/digest-kinds.md` §6 "Placed classes"). At C++17, C++20 and
//! C++23, and in C.
//!
//! The pairs move the declaration `struct Q;` of a namespace from behind the
//! function to in front of it. The function's text is one, but `struct Q` in it
//! declares a class of the block in one image and names the namespace's in the
//! other: the function must differ by its digest, not by an unknown.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use slip_digest::tree::{ByteRange, EntityTree, TreeContext, holed_at_places};
use slip_digest::{Cause, Detail, Input, Options, ReadOnly};
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::stmt::StmtKind;
use slip_kiln::kiln::ast::{DeclId, StmtId};
use slip_model::Digest;
use slip_model::keys::RuleTable;

const CXX: [&str; 3] = ["c++17", "c++20", "c++23"];

/// The digests and the causes of each unit's name.
type Units = BTreeMap<String, BTreeSet<(Digest, Option<Cause>)>>;

fn parsed<R: Send>(text: &str, std: &str, f: impl FnOnce(&Ast, Units) -> R + Send) -> R {
    common::on_walk_stack(move || {
        let files = [("main.cpp", text)];
        let snippet =
            slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std };
        let extra = slip_kiln::snippet::Extra::default();
        slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
            assert_eq!(p.errors, 0, "{std}: {text}\n{}", p.diagnostics);
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let rules = RuleTable::empty();
            let options = Options {
                rules: &rules,
                read_only: ReadOnly::NO_FILE,
                existing: &[],
                existing_local: &[],
                existing_openings: &[],
                detail: Detail::All,
                names: true,
                rule_use: false,
                owned_lists: false,
                symbols: None,
                reach_net: false,
                tokens: &[],
            };
            let out = slip_digest::digest(&input, &options);
            let mut units = Units::new();
            for u in common::index(&out).into_values().flatten() {
                units.entry(u.name).or_default().insert((u.digest, u.cause));
            }
            f(p.ast, units)
        })
        .expect("parses")
    })
}

fn units(text: &str, std: &str) -> Units {
    parsed(text, std, |_, u| u)
}

/// The names whose units differ.
fn differences(a: &Units, b: &Units) -> BTreeSet<String> {
    let names: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    names.into_iter().filter(|n| a.get(*n) != b.get(*n)).cloned().collect()
}

fn indeterminate(u: &Units) -> Vec<(String, Cause)> {
    u.iter().flat_map(|(n, all)| all.iter().filter_map(|x| x.1).map(|c| (n.clone(), c))).collect()
}

/// A position, what is written before the function, and the function.
const POSITIONS: &[(&str, &str, &str)] = &[
    ("variable", "", "int f() { struct Q *p = nullptr; return p ? 1 : 0; }"),
    ("two declarators", "", "int f() { struct Q *p = nullptr, *q = p; return p == q; }"),
    (
        "two classes in one declaration",
        "",
        "int f() { int (*p)(struct Q *, struct R *) = nullptr; return p ? 1 : 0; }",
    ),
    ("nested block", "", "int f() { { { struct Q *p = nullptr; return p ? 1 : 0; } } }"),
    ("alias", "", "int f() { using P = struct Q *; P p = nullptr; return p ? 1 : 0; }"),
    ("typedef that nothing uses", "", "int f() { typedef struct Q *P; return 0; }"),
    ("block function's parameter", "", "int f() { int g(struct Q *); return 0; }"),
    ("block function's result", "", "int f() { struct Q *g(); return 0; }"),
    ("cast", "", "int f() { return (struct Q *)nullptr ? 1 : 0; }"),
    ("named cast", "", "int f(void *v) { return static_cast<struct Q *>(v) ? 1 : 0; }"),
    ("sizeof", "", "int f() { return sizeof(struct Q *); }"),
    ("sizeof whose value is dropped", "", "int f() { (void)sizeof(struct Q *); return 0; }"),
    ("noexcept", "", "int f() { return noexcept((struct Q *)nullptr); }"),
    (
        "template argument",
        "template <class T> bool id(T t) { return t; }\n",
        "int f() { return id<struct Q *>(nullptr); }",
    ),
    (
        "condition of if",
        "",
        "int f(void *v) { if (struct Q *p = (struct Q *)v) return p != nullptr; return 0; }",
    ),
    (
        "condition of if without a variable",
        "",
        "int f() { if (sizeof(struct Q *) == 8) return 1; return 0; }",
    ),
    ("while", "", "int f() { while (sizeof(struct Q *) == 1) { } return 0; }"),
    ("do", "", "int f() { do { } while (sizeof(struct Q *) == 1); return 0; }"),
    ("head of for", "", "int f() { for (struct Q *p = nullptr; p;) { } return 0; }"),
    (
        "step of for",
        "",
        "int f() { for (int i = 0; i < 9; i += sizeof(struct Q *)) { } return 0; }",
    ),
    ("switch", "", "int f() { switch (sizeof(struct Q *)) { default: return 1; } }"),
    ("case", "", "int f(int i) { switch (i) { case sizeof(struct Q *): return 1; } return 0; }"),
    (
        "catch",
        "",
        "int f() { try { throw 1; } catch (struct Q **) { return 1; } catch (...) { } return 0; }",
    ),
    (
        "lambda's parameter",
        "",
        "int f() { return [](struct Q *p) { return p ? 1 : 0; }(nullptr); }",
    ),
    ("lambda's result", "", "int f() { return []() -> struct Q * { return nullptr; }() ? 1 : 0; }"),
    ("lambda's body", "", "int f() { return [] { struct Q *p = nullptr; return p ? 1 : 0; }(); }"),
    (
        "generic lambda's body",
        "",
        "int f() { auto l = [](auto) { struct Q *p = nullptr; return p ? 1 : 0; }; return sizeof(l); }",
    ),
    ("static_assert", "", "int f() { static_assert(sizeof(struct Q *) > 1); return 0; }"),
    ("bound of an array", "", "int f() { int a[sizeof(struct Q *)] = {}; return a[0]; }"),
    ("alignas", "", "int f() { alignas(sizeof(struct Q *)) int k = 0; return k; }"),
    ("enumerator", "", "int f() { enum { A = sizeof(struct Q *) }; return A; }"),
    (
        "member of a local class",
        "",
        "int f() { struct L { struct Q *q; int m; }; L l{}; return l.m; }",
    ),
    (
        "member's parameter in a local class",
        "",
        "int f() { struct L { int m(struct Q *) { return 2; } }; return L().m(nullptr); }",
    ),
    (
        "class in a local class",
        "",
        "int f() { struct L { struct M { struct Q *q; } m; }; L l{}; return l.m.q ? 1 : 0; }",
    ),
    (
        "body of a member of a local class",
        "",
        "int f() { struct L { int m() { struct Q *p = nullptr; return p ? 1 : 0; } }; return L().m(); }",
    ),
    (
        "constructor's initializer",
        "struct C { int n; C(); };\n",
        "C::C() : n(sizeof(struct Q *)) { }",
    ),
    (
        "constructor's function-try block",
        "struct C { int n; C(); };\n",
        "C::C() try : n(1) { } catch (struct Q **) { }",
    ),
    ("declared twice", "", "int f() { struct Q *p = nullptr; struct Q *q = p; return p == q; }"),
];

/// The other units that name the class, by position: the block function's key
/// holds it, and a local class behind it has another number.
const OTHER_UNITS: &[(&str, &[&str])] = &[
    ("block function's parameter", &["g(Q *)"]),
    ("block function's result", &["g()"]),
    ("template argument", &["id<Q *>(Q *)", "id<Q *>(Q *)::<definition>"]),
    (
        "member's parameter in a local class",
        &[
            "f()::local(0)::L()",
            "f()::local(0)::L()::<exception_spec>",
            "f()::local(1)::L()",
            "f()::local(1)::L()::<exception_spec>",
        ],
    ),
];

#[test]
fn a_placed_class_is_the_block_s_own_and_not_the_namespace_s() {
    for &(what, before, function) in POSITIONS {
        let others = OTHER_UNITS.iter().find(|o| o.0 == what).map_or(&[][..], |o| o.1);
        for std in CXX {
            let own = units(&format!("{before}{function}\nstruct Q;\n"), std);
            let named = units(&format!("{before}struct Q;\n{function}\n"), std);
            assert_eq!(indeterminate(&own), [], "{what} {std}");
            assert_eq!(indeterminate(&named), [], "{what} {std}");
            let mut differ = differences(&own, &named);
            for other in others {
                assert!(differ.remove(*other), "{what} {std}: {other}");
            }
            let [name] = &differ.iter().collect::<Vec<_>>()[..] else {
                panic!("{what} {std}: {differ:?}")
            };
            assert!(name.starts_with("f(") || *name == "C::C()", "{what} {std}: {name}");
        }
    }
}

/// A program's name and text, the declarations of its statements that have
/// any, and the class or namespace whose written members follow.
type Request<'a> = (&'a str, &'a str, &'a [&'a str], &'a str, &'a [&'a str]);

/// The programs of the request to the front end, each with the lists it
/// gives. At C++17, C++20 and C++23.
const REQUEST: &[Request] = &[
    ("block", "void f() { struct Q *p; }", &["Q p"], "", &[]),
    ("cast", "int f() { return (struct Q *)0 == 0; }", &["Q"], "", &[]),
    (
        "defined later",
        "void f() { struct Q *p; struct Q { int v; } x; p = &x; }",
        &["Q p", "Q x"],
        "",
        &[],
    ),
    ("for", "int f() { for (struct Q *p = nullptr; p;) return 1; return 0; }", &["Q p"], "", &[]),
    ("block function", "void f() { void g(struct P *); }", &["P g"], "", &[]),
    (
        "if",
        "int f(void *v) { if (struct Q *p = static_cast<struct Q *>(v)) return p != nullptr; return 0; }",
        &["Q"],
        "",
        &[],
    ),
    ("known", "struct Q; void f() { struct Q *p; }", &["p"], "", &[]),
    ("two declarators", "void f() { struct Q *p, *q; }", &["Q p q"], "", &[]),
    (
        "typedef and alias",
        "void f() { typedef struct Q *T; using U = struct R *; }",
        &["Q T", "R U"],
        "",
        &[],
    ),
    (
        "member of a class defined outside",
        "namespace legacy { struct A { struct N; }; } struct legacy::A::N { struct Y *p; };",
        &[],
        "N",
        &["Y", "p"],
    ),
    (
        "member function",
        "namespace n { struct N { struct R *h(struct P *); }; }",
        &[],
        "N",
        &["R", "P", "h"],
    ),
    ("member", "namespace n { struct N { int a; struct Y *p; }; }", &[], "N", &["a", "Y", "p"]),
    (
        "known member",
        "namespace legacy { struct Y; struct A { struct N; }; } struct legacy::A::N { struct Y *p; };",
        &[],
        "N",
        &["p"],
    ),
    ("parameter", "namespace n { void g(struct P *); }", &[], "n", &["P", "g"]),
    ("known parameter", "namespace n { struct P; void g(struct P *); }", &[], "n", &["P", "g"]),
    ("return type", "namespace n { struct R *h(); }", &[], "n", &["R", "h"]),
    ("known return type", "namespace n { struct R; struct R *h(); }", &[], "n", &["R", "h"]),
];

#[test]
fn the_programs_of_the_request_have_their_lists_and_digests() {
    let name = |ast: &Ast, d: DeclId| {
        ast.decls.get(d).name().as_ident().map(|s| ast.symbols().as_str(s).to_owned())
    };
    // Without the special members, which have no name of this kind.
    let names = |ast: &Ast, list: Vec<DeclId>| -> Vec<String> {
        list.into_iter().filter_map(|d| name(ast, d)).collect()
    };
    for &(what, text, statements, scope, written) in REQUEST {
        for std in CXX {
            parsed(text, std, |ast, units| {
                assert_eq!(indeterminate(&units), [], "{what} {std}");
                let lists: Vec<String> = statements_of(ast)
                    .map(|s| match ast.stmts.get(s).kind() {
                        StmtKind::DeclStmt => ast.stmt_lexical_decls(s).unwrap().collect(),
                        _ => ast.stmt_declared_classes(s).unwrap().collect::<Vec<_>>(),
                    })
                    .map(|list| names(ast, list).join(" "))
                    .filter(|list| !list.is_empty())
                    .collect();
                assert_eq!(lists, statements, "{what} {std}");
                if scope.is_empty() {
                    return;
                }
                // The definition, if the class has a declaration in front of it.
                let scopes: Vec<Vec<String>> = ast
                    .decls
                    .ids()
                    .filter(|&d| {
                        name(ast, d).as_deref() == Some(scope)
                            && matches!(
                                ast.decls.get(d).kind(),
                                DeclKind::CXXRecord | DeclKind::Namespace
                            )
                    })
                    .map(|d| names(ast, ast.lexical_members(d).unwrap().collect()))
                    .filter(|list| !list.is_empty())
                    .collect();
                let [list] = &scopes[..] else { panic!("{what} {std}: {scopes:?}") };
                // The class's own name is a member of it.
                let list: Vec<&String> = list.iter().filter(|n| *n != scope).collect();
                assert_eq!(list, written, "{what} {std}");
            });
        }
    }
}

fn statements_of(ast: &Ast) -> impl Iterator<Item = StmtId> + '_ {
    (1..=ast.stmts.len()).filter_map(|i| StmtId::try_new(u32::try_from(i).ok()?))
}

/// Two texts of one function that a careless reading would take for the same.
const PAIRS: &[(&str, &str, &str)] = &[
    (
        "two classes of two blocks, or one of the block around them",
        "int f() { { struct E *a = nullptr; } { struct E *b = nullptr; return !b; } }",
        "int f() { struct E *z; { struct E *a = nullptr; } { struct E *b = nullptr; return !b; } }",
    ),
    (
        "the declaration in another block",
        "int f() { { struct E *p = nullptr; } struct E *q = nullptr; return !q; }",
        "int f() { struct E *p = nullptr; { struct E *q = nullptr; } return !p; }",
    ),
    (
        "a later definition of another size",
        "int f() { struct E *p = nullptr; struct E { char c[5]; }; return p ? 0 : sizeof(*p); }",
        "int f() { struct E *p = nullptr; struct E { char c[3]; }; return p ? 0 : sizeof(*p); }",
    ),
    (
        "a later definition in an inner block, which is another class",
        "int f() { struct E *p = nullptr; struct E { int m; }; return p ? 1 : 0; }",
        "int f() { struct E *p = nullptr; { struct E { int m; }; } return p ? 1 : 0; }",
    ),
    (
        "the class of a local class's member, or of the block",
        "int f() { struct L { struct E *e; }; struct E *p = L().e; return p ? 1 : 0; }",
        "int f() { struct L { struct E; E *e; }; struct E *p = nullptr; return p ? 1 : 0; }",
    ),
];

#[test]
fn two_images_with_other_placed_classes_differ() {
    for (what, a, b) in PAIRS {
        for std in CXX {
            let (a, b) = (units(a, std), units(b, std));
            assert_eq!((indeterminate(&a), indeterminate(&b)), (vec![], vec![]), "{what} {std}");
            assert!(differences(&a, &b).contains("f()"), "{what} {std}");
        }
    }
}

/// Where the class is written matters, not what is around it.
#[test]
fn a_function_with_a_placed_class_is_one_unit_wherever_it_stands() {
    for &(what, before, function) in POSITIONS {
        for std in CXX {
            let alone = units(&format!("{before}{function}\n"), std);
            let beside = units(&format!("{before}int k();\n\n{function}\nstruct Z;\n"), std);
            let differ = differences(&alone, &beside);
            let expected = ["Z", "k()"].map(str::to_owned);
            assert!(differ.iter().all(|n| expected.contains(n)), "{what} {std}: {differ:?}");
        }
    }
}

/// A statement that is indeterminate for a reason of its own still declares
/// its class: the unit has that cause alone.
#[test]
fn an_indeterminate_statement_declares_its_class() {
    let array = Cause::Unsupported("TypeView/VariableArray");
    for std in CXX {
        let text = "int f(int n) { int (*p)[n + sizeof(struct Q *)] = nullptr; struct R { int m; }; \
                    R r{1}; return r.m + (p ? 1 : 0); }";
        let causes: BTreeSet<Cause> =
            indeterminate(&units(text, std)).iter().map(|x| x.1).collect();
        assert_eq!(causes, BTreeSet::from([array]), "{std}");
    }
}

/// The class named `name` whose function an instantiation made, by the front
/// end's record (`Ast::instantiated_from`).
fn instantiated_class(ast: &Ast, name: &str) -> DeclId {
    let made = |d: DeclId| {
        ast.decls
            .get(d)
            .ctx()
            .is_some_and(|f| ast.decls.function(f).is_some() && ast.instantiated_from(f).is_some())
    };
    let named = |d: DeclId| {
        ast.decls.get(d).name().as_ident().is_some_and(|s| ast.symbols().as_str(s) == name)
    };
    let found: Vec<DeclId> = ast
        .decls
        .ids()
        .filter(|&d| ast.decls.get(d).kind() == DeclKind::CXXRecord && named(d) && made(d))
        .collect();
    let [d] = found[..] else { panic!("{name}: {found:?}") };
    d
}

/// Whether a list of the front end holds `d`.
fn is_listed(ast: &Ast, d: DeclId) -> bool {
    statements_of(ast).any(|s| {
        ast.stmt_declared_classes(s).expect("no image").any(|x| x == d)
            || (ast.stmts.get(s).kind() == StmtKind::DeclStmt
                && ast.stmt_lexical_decls(s).expect("no image").any(|x| x == d))
    })
}

/// LIMIT, to turn when the front end lists the classes of an instantiated
/// body: no list holds the class that the body of `o<int>` declares, and an
/// empty list is no answer. The definition that uses the class is
/// indeterminate, by that cause alone, and the digest gives the class no
/// number: `R` behind it, which a list has, is the first local type. The
/// pattern has both.
#[test]
fn an_instantiated_body_s_class_has_no_number_and_its_use_is_indeterminate() {
    let text = "template <class T> int o(T) { struct Y *p = nullptr; struct R { int m() { return 3; } }; \
                R r; return p ? 1 : r.m(); }\nint main() { return o(1); }\n";
    for std in CXX {
        parsed(text, std, |ast, units| {
            assert!(!is_listed(ast, instantiated_class(ast, "Y")), "{std}");
            assert!(is_listed(ast, instantiated_class(ast, "R")), "{std}");
            assert_eq!(
                indeterminate(&units),
                [("o<int>(int)::<definition>".to_owned(), Cause::UndeclaredLocal)],
                "{std}"
            );
            assert!(units.contains_key("o<int>(int)::local(0)::R()"), "{std}: {:?}", units.keys());
            assert!(!units.keys().any(|n| n.contains("local(1)")), "{std}: {:?}", units.keys());
        });
    }
}

/// An instantiated body can declare a class that nothing in its digest meets:
/// the array's type holds only the bound. The definition is then the same
/// whether the class is the block's or the namespace's, and the template says
/// that it is not.
#[test]
fn a_class_that_an_instantiation_does_not_show_is_in_its_template() {
    let (template, main) = (
        "template <class T> int o(T) { int a[sizeof(struct E *)] = {}; return a[0]; }\n",
        "int main() { return o(1); }\n",
    );
    for std in CXX {
        let own = units(&format!("{template}struct E;\n{main}"), std);
        let named = units(&format!("struct E;\n{template}{main}"), std);
        assert_eq!((indeterminate(&own), indeterminate(&named)), (vec![], vec![]), "{std}");
        assert!(own.contains_key("o<int>(int)::<definition>"), "{std}");
        let expected = "template <class> int o(type-parameter-0-0)".to_owned();
        assert_eq!(differences(&own, &named), BTreeSet::from([expected]), "{std}");
    }
}

/// LIMIT, to turn with the front end: three valid programs (clang++ 19 and
/// g++ 13 build them, C++17 to C++23) whose instantiation it rejects. A unit
/// with an error has no digest.
#[test]
fn the_front_end_rejects_three_instantiations_with_a_placed_class() {
    let programs = [
        (
            "template <class T> struct C { int m() { struct Q *p = nullptr; return p ? 1 : 0; } };\n\
             int main() { return C<int>().m(); }\n",
            "kiln: internal error: member 'Q' of 'm' was not instantiated and no diagnostic says why",
        ),
        (
            "template <class T> int o(T) { return [] { struct Q *p = nullptr; return p ? 1 : 0; }(); }\n\
             int main() { return o(1); }\n",
            "no member named 'Q' in 'auto () const'",
        ),
        (
            "template <class T> struct C { template <class U> int m(U) { return sizeof(struct Q *); } };\n\
             int main() { return C<int>().m(1); }\n",
            "no member named 'Q' in 'int (type-parameter-0-0)'",
        ),
    ];
    for std in CXX {
        for (text, diagnostic) in programs {
            let files = [("main.cpp", text)];
            let snippet = slip_kiln::snippet::Snippet {
                files: &files,
                main: "main.cpp",
                include: &[""],
                std,
            };
            let (errors, said) =
                slip_kiln::snippet::parse(&snippet, |p| (p.errors, p.diagnostics.clone()))
                    .expect("parses");
            assert_eq!(errors, 1, "{std}: {text}\n{said}");
            assert!(said.contains(&format!("error: {diagnostic}")), "{std}: {text}\n{said}");
        }
    }
}

/// Functions whose noexcept-specifier declares the class, with the unit that
/// has the function: of a local class's member the unit of the block.
const SIGNATURES: &[(&str, &str, &str)] = &[
    (
        "member of a local class",
        "int f() { struct L { void m() noexcept(sizeof(struct Q *) == 8) {} }; return noexcept(L().m()); }",
        "f()",
    ),
    (
        "constructor",
        "int f() { struct L { L() noexcept(sizeof(struct Q *) == 8) {} }; return noexcept(L()); }",
        "f()",
    ),
    (
        "destructor",
        "int f() { struct L { ~L() noexcept(sizeof(struct Q *) == 8) {} }; return noexcept(L()); }",
        "f()",
    ),
    (
        "conversion function",
        "int f() { struct L { operator int() noexcept(sizeof(struct Q *) == 8) { return 1; } }; return L(); }",
        "f()",
    ),
    (
        "member of a class in a local class",
        "int f() { struct L { struct M { void m() noexcept(sizeof(struct Q *) == 8) {} }; }; return noexcept(L::M().m()); }",
        "f()",
    ),
    (
        "beside a class of the block",
        "int f() { struct L { void m(struct R *) noexcept(sizeof(struct Q *) == 8) {} }; return noexcept(L().m(nullptr)); }",
        "f()",
    ),
    (
        "behind a class of a default argument",
        "int f() { struct L { int m(int n = [] { return 2; }()) noexcept(sizeof(struct Q *) == 8) { return n; } }; return L().m(); }",
        "f()",
    ),
    (
        "in front of a class of the body",
        "int f() { struct L { int m() noexcept(sizeof(struct Q *) == 8) { struct R { int k; } r{1}; return r.k; } }; return L().m(); }",
        "f()",
    ),
    (
        "member of a class of the namespace",
        "struct L { void m() noexcept(sizeof(struct Q *) == 8) {} }; int f() { return noexcept(L().m()); }",
        "L::m()",
    ),
    (
        "declared alone",
        "struct L { void m() noexcept(sizeof(struct Q *) == 8); }; int f() { return noexcept(L().m()); }",
        "L::m()",
    ),
    (
        "friend",
        "struct L { friend void m(L) noexcept(sizeof(struct Q *) == 8) {} }; int f() { return noexcept(m(L())); }",
        "m(L)",
    ),
];

/// A class that the noexcept-specifier of a member function first declares is
/// that function's own: the front end lists it with the class body and gives
/// it the function as its context. The function declares it. The function
/// around a local class does not, and keeps its digest's meaning: before, it
/// had a class in its list that its numbering lacked, and was indeterminate as
/// a whole.
#[test]
fn a_class_of_a_noexcept_specifier_is_the_member_function_s() {
    for &(what, text, unit) in SIGNATURES {
        for std in CXX {
            let own = units(&format!("{text}\nstruct Q;\n"), std);
            let named = units(&format!("struct Q;\n{text}\n"), std);
            assert_eq!(indeterminate(&own), [], "{what} {std}");
            assert_eq!(indeterminate(&named), [], "{what} {std}");
            let expected = [unit.to_owned(), format!("{unit}::<operands>")];
            assert_eq!(differences(&own, &named), expected.into(), "{what} {std}");
        }
    }
}

/// The locating tree of function `name` in `text`.
fn tree(text: &str, std: &str, name: &str) -> EntityTree {
    common::on_walk_stack(|| {
        let files = [("main.cpp", text)];
        let snippet =
            slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std };
        let extra = slip_kiln::snippet::Extra::default();
        slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
            assert_eq!(p.errors, 0, "{std}: {text}\n{}", p.diagnostics);
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &|_| Vec::new(),
                inclusions: Some(p.inclusions()),
            };
            let named = |d: DeclId| {
                p.ast.decls.function(d).is_some()
                    && p.ast.decls.get(d).name().as_ident().map(|s| p.ast.symbols().as_str(s))
                        == Some(name)
            };
            let function = p.ast.decls.ids().find(|&d| named(d)).expect("the function");
            let rules = RuleTable::empty();
            TreeContext::new(&input, p.unit().tokens(), &rules).entity_tree(function)
        })
        .expect("parses")
    })
}

/// The digest of `name`'s tree with a hole at its one call `k()`.
fn holed(text: &str, std: &str, name: &str) -> Digest {
    let tree = tree(text, std, name);
    assert_eq!(tree.cause, None, "{std}: {text}");
    let at = u32::try_from(text.rfind("k()").unwrap()).unwrap() - tree.base_offset;
    holed_at_places(&tree, &[ByteRange::new(at, 3)]).unwrap()
}

/// What verify compares outside the holes of an accepted edit is the tree. In
/// none of these does another node show the class: the type holds only the
/// bound, and the call `k()` is the hole.
#[test]
fn the_locating_tree_shows_a_placed_class_outside_the_hole() {
    for (what, name, function) in [
        ("declaration", "f", "int f() { int a[sizeof(struct E *)] = {}; return a[0] + k(); }"),
        ("statement", "f", "int f() { return sizeof(int[sizeof(struct E *)]) + k(); }"),
        (
            "behind another local type",
            "f",
            "int f() { struct A { int m; } x{1}; int a[sizeof(struct E *)] = {}; return a[0] + x.m + k(); }",
        ),
        (
            "statement behind another local type",
            "f",
            "int f() { struct A { int m; } x{1}; return sizeof(int[sizeof(struct E *)]) + x.m + k(); }",
        ),
        (
            "noexcept-specifier",
            "m",
            "struct L { int m() noexcept(sizeof(struct E *) == 8) { return k(); } };",
        ),
        (
            "noexcept-specifier behind another local type",
            "m",
            "struct L { int m(int n = [] { return 2; }()) noexcept(sizeof(struct E *) == 8) { return n + k(); } };",
        ),
    ] {
        for std in CXX {
            let own = format!("int k();\n{function}\nstruct E;\n");
            let named = format!("int k();\nstruct E;\n{function}\n");
            assert_ne!(holed(&own, std, name), holed(&named, std, name), "{what} {std}");
            // The class itself, and not only that there is one.
            let other = own.replace("struct E", "union E");
            assert_ne!(holed(&own, std, name), holed(&other, std, name), "{what} {std}");
        }
    }
}
