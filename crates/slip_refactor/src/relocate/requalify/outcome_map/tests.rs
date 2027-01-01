use slip_kiln::ParseOptions;
use slip_kiln::kiln::definition_lookup::MergedEntity;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;

use super::*;
use crate::case_scratch::Scratch;

/// WP-986, `spec/landed/migrate/WP-986.md` §1. Each error of the front end's merge check
/// is told by its own name, a collision with its kind too, and each declaration by its
/// name. No declaration id is in a text.
#[test]
fn wp986_each_refusal_has_the_front_ends_word_and_the_names() {
    use DeclIdentityMoveError as Error;
    use DestinationCollisionKind::{Clash, OneEntity, SpecializationMayRebind};
    let scratch = Scratch::in_test_root_or_temp("wp986-refusals").unwrap();
    let main = b"namespace acme { int g(int); }
namespace legacy { int g(int); template <class T> int t(T); template <> int t(char); }\n";
    let tree = Tree::new(&scratch, "case", &[("m.cpp", &main[..])]).unwrap();
    let observer = tree.observer("m.cpp", "c++17", &[]);
    let (_, told) = tree
        .parse(&observer, &ParseOptions::default(), |unit| {
            let ast = unit.ast();
            let named = |name: &str| {
                let mut ids = ast.decls.ids();
                ids.find(|&d| slip_digest::display_name(ast, d) == name)
                    .unwrap_or_else(|| panic!("no {name}"))
            };
            let (incoming, existing) = (named("legacy::g(int)"), named("acme::g(int)"));
            let special = ast.decls.ids().find(|&d| ast.spec_info(d).is_some()).unwrap();
            let primary = ast.spec_info(special).unwrap().1.template;
            let name = |d| slip_digest::display_name(ast, d);
            // The words, of the two declarations that are given with them.
            let refusal = |error: &Error, incoming| {
                let (words, named) = refusal(ast, error);
                assert_eq!(named, [incoming, existing]);
                words
            };
            let collision =
                |kind| refusal(&Error::DestinationCollision { incoming, existing, kind }, incoming);
            let mut told = vec![
                (collision(Clash), "DestinationCollision Clash".to_owned()),
                (
                    refusal(
                        &Error::DestinationAmbiguous { incoming, scope: ast.tu, existing },
                        incoming,
                    ),
                    "DestinationAmbiguous".to_owned(),
                ),
                (
                    refusal(&Error::DestinationInlineMismatch { incoming, existing }, incoming),
                    "DestinationInlineMismatch".to_owned(),
                ),
            ];
            for (entity, word) in [
                (MergedEntity::Function, "Function"),
                (MergedEntity::Variable, "Variable"),
                (MergedEntity::ClassOrEnum, "ClassOrEnum"),
                (MergedEntity::TypedefName, "TypedefName"),
                (MergedEntity::NamespaceAlias, "NamespaceAlias"),
            ] {
                let begin = format!("DestinationCollision OneEntity({word})");
                told.push((collision(OneEntity(entity)), begin));
            }
            for (said, begin) in told {
                assert_eq!(said, format!("{begin}: `legacy::g(int)` and `acme::g(int)`"));
            }
            let rebind = Error::DestinationCollision {
                incoming: special,
                existing,
                kind: SpecializationMayRebind { primary },
            };
            assert!(name(primary).starts_with("legacy::t"), "{}", name(primary));
            assert_ne!(name(special), name(primary));
            assert_eq!(
                refusal(&rebind, special),
                format!(
                    "DestinationCollision SpecializationMayRebind: `{}` and `acme::g(int)`, \
                     primary `{}`",
                    name(special),
                    name(primary)
                )
            );
            for (error, word) in [
                (Error::StayInUnnamedNamespace(incoming), "StayInUnnamedNamespace"),
                (Error::InvalidStay(incoming), "InvalidStay"),
                (Error::Unkeyable(incoming), "Unkeyable"),
            ] {
                let said = (format!("{word}: `legacy::g(int)`"), vec![incoming]);
                assert_eq!(super::refusal(ast, &error), said);
            }
            let none = ("InvalidNamespacePath".to_owned(), vec![]);
            assert_eq!(super::refusal(ast, &Error::InvalidNamespacePath), none);
        })
        .unwrap();
    told.unwrap();
}

/// `spec/landed/migrate/WP-1047.md` §1: a declaration that a refusal names is a row with
/// its kind. What is no function, variable, class or enumeration is `declared`.
#[test]
fn wp1057_a_named_declaration_has_the_kind_of_its_row() {
    let scratch = Scratch::in_test_root_or_temp("wp1057-kinds").unwrap();
    let main = b"namespace legacy {
int f(int);
template <class T> int ft(T);
extern int v;
template <class T> constexpr int vt = 1;
struct C;
template <class T> struct CT;
enum class E { One };
using A = int;
}\n";
    let tree = Tree::new(&scratch, "case", &[("m.cpp", &main[..])]).unwrap();
    let observer = tree.observer("m.cpp", "c++17", &[]);
    let (_, told) = tree
        .parse(&observer, &ParseOptions::default(), |unit| {
            let ast = unit.ast();
            let of = |kind| {
                let mut ids = ast.decls.ids();
                let own = |d| {
                    let name = slip_digest::display_name(ast, d);
                    ast.decls.get(d).kind() == kind && name.starts_with("legacy::")
                };
                let d = ids.find(|&d| own(d)).unwrap_or_else(|| panic!("no {kind:?}"));
                let error = DeclIdentityMoveError::Unkeyable(d);
                let [row] = &no_move(unit, &error).declarations[..] else { panic!("{kind:?}") };
                row.kind
            };
            for (kind, row) in [
                (DeclKind::Function, RowKind::Function),
                (DeclKind::FunctionTemplate, RowKind::Function),
                (DeclKind::Var, RowKind::Variable),
                (DeclKind::VarTemplate, RowKind::Variable),
                (DeclKind::CXXRecord, RowKind::Class),
                (DeclKind::ClassTemplate, RowKind::Class),
                (DeclKind::Enum, RowKind::Enumeration),
                (DeclKind::TypeAlias, RowKind::Declared),
            ] {
                assert_eq!(of(kind), row, "{kind:?}");
            }
        })
        .unwrap();
    told.unwrap();
}

/// What `sides` says of `a.cpp`, by name and kind: the namespaces that move, the
/// entities that stay and the specializations that do. `m.h` alone is read-only.
fn told(tag: &str, macros: &str, main: &str) -> [Vec<String>; 3] {
    asked(tag, macros, main).unwrap()
}

/// What the run asks of a parse. Without it no declaration is known to be read-only.
fn recorded() -> ParseOptions<'static> {
    let mut options = ParseOptions::default();
    options.decl_extents_only = true;
    options.pp_record = true;
    options.resolve_skipped_includes = true;
    options
}

/// [`told`], or why `sides` has no answer.
fn asked(tag: &str, macros: &str, main: &str) -> Result<[Vec<String>; 3], String> {
    let scratch = Scratch::in_test_root_or_temp(&format!("wp996-{tag}")).unwrap();
    let files = [("m.h", macros.as_bytes()), ("a.cpp", main.as_bytes())];
    let tree = Tree::new(&scratch, "case", &files).unwrap();
    let observer = tree.observer("a.cpp", "gnu++23", &[]);
    let options = recorded();
    let of = |unit: &Unit<'_>| {
        let (ast, sm) = (unit.ast(), unit.sm());
        let path = |f: FileId| sm.file_name(f).as_bytes().to_vec();
        let input = Input { ast, sm, subject_path: &path, inclusions: unit.inclusions() };
        let dependency = |f: FileId| sm.file_name(f).ends_with("m.h");
        let mut keys = Keys::with_read_only(&input, ReadOnly::new(&dependency));
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let sides = sides(ast, &rule, &[], &mut keys)?;
        Ok([sides.moved, sides.stays, sides.retained].map(|ids| {
            let of =
                |d| format!("{:?} {}", ast.decls.get(d).kind(), slip_digest::display_name(ast, d));
            ids.into_iter().map(of).collect()
        }))
    };
    tree.parse(&observer, &options, of).unwrap().1.unwrap()
}

/// WP-996. A macro of a read-only header writes a template in a namespace that moves, and
/// its text spells the name of the template's parameter. The template moves, and the
/// parameter is on no list: its place is that of the template. So is a parameter of a
/// declarator. What the macro names itself is an entity of the header and stays, unless only
/// the translation unit knows it.
#[test]
fn wp996_a_unit_that_a_macro_writes_moves_with_its_parameters() {
    let moved = vec!["Namespace legacy".to_owned()];
    for (tag, text) in [
        ("template", "template <class T> int N(T x) { return x; }"),
        ("function", "int N(int x) { return x; }"),
        ("class", "template <class T> struct N { T v; }; template <class T> N(T) -> N<T>;"),
        ("value", "template <int V> int N() { return V; }"),
        ("template-template", "template <template <class> class C> int N() { return 0; }"),
        ("partial", "template <class T> int N = 1; template <class T> int N<T *> = 2;"),
        ("pointer", "int (*N)(int x) = nullptr;"),
        ("function-type", "typedef int N(int x);"),
    ] {
        let define = format!("#define DEFINE(N) {text}\n");
        for body in ["namespace { DEFINE(unit) }", "DEFINE(unit)"] {
            let main = format!("#include \"m.h\"\nnamespace legacy {{ {body} }}\n");
            let expected = [moved.clone(), vec![], vec![]];
            assert_eq!(told(tag, &define, &main), expected, "{tag}: {body}");
        }
    }
    let spelled = "#define DEFINE() template <class T> int unit(T x) { return x; }\n";
    let main = "#include \"m.h\"\nnamespace legacy { DEFINE() }\n";
    let stays = vec!["FunctionTemplate legacy::unit".to_owned()];
    assert_eq!(told("spelled", spelled, main), [moved.clone(), stays, vec![]]);
    // Only this translation unit knows the template of an unnamed namespace (WP-1075).
    let main = "#include \"m.h\"\nnamespace legacy { namespace { DEFINE() } }\n";
    assert_eq!(told("spelled-local", spelled, main), [moved, vec![], vec![]]);
}

/// WP-1037. A `using enum` and an `asm` of an owned file are on no list; those of a
/// read-only one stay, as all of it does. A function or variable with C linkage that
/// another namespace declares first is on no list either. One that `legacy` declares first
/// stays by its own file, as every entity does.
#[test]
fn wp1037_what_the_namespace_does_not_place_is_on_no_list() {
    let moved = vec!["Namespace legacy".to_owned()];
    let content = "namespace legacy { enum class E { a = 4 }; using enum E; asm(\"\"); }\n";
    let owned = format!("#include \"m.h\"\n{content}");
    assert_eq!(told("content", "", &owned), [moved.clone(), vec![], vec![]]);
    let stays = ["Enum legacy::E", "UsingEnum legacy::E", "FileScopeAsm legacy::(unnamed)"];
    let stays = stays.map(str::to_owned).to_vec();
    let main = "#include \"m.h\"\nnamespace legacy { int g(); }\n";
    assert_eq!(told("content-read-only", content, main), [moved.clone(), stays, vec![]]);

    let declares = |namespace: &str| {
        format!("namespace {namespace} {{ extern \"C\" {{ int cf(int); extern int cv; }} }}\n")
    };
    let main = format!("#include \"m.h\"\n{}", declares("legacy"));
    for first in ["acme", "other"] {
        let expected = [moved.clone(), vec![], vec![]];
        assert_eq!(told(first, &declares(first), &main), expected, "{first}");
    }
    let [namespaces, stays, retained] = told("legacy-first", &declares("legacy"), &main);
    assert_eq!((namespaces, stays.len(), retained), (moved, 2, vec![]), "{stays:?}");
}

/// WP-1037. An owned `asm` in the namespace is on no list if its text spells what it names.
/// If the assembler makes names of it, the question whether it moves is asked and has no
/// answer. At global scope it is not asked, and in a read-only file the `asm` stays.
#[test]
fn wp1037_an_asm_that_makes_names_keeps_the_question() {
    let moved = vec!["Namespace legacy".to_owned()];
    let inside = |text: &str| format!("namespace legacy {{ int f(); {text} }}\n");
    for text in [r#"asm("");"#, r#"asm(".globl x");"#, r#"asm("nop\n\tnop");"#] {
        let expected = [moved.clone(), vec![], vec![]];
        assert_eq!(told("asm-spells", "", &inside(text)), expected, "{text}");
    }
    for text in [
        r#"asm(".irp p,legacy\n.globl _ZN6\\p\\()1fEv\n.endr");"#,
        r#"asm(".macro name\n.endm");"#,
        r#"namespace in { asm(".IRP p,x\n.endr"); }"#,
        r#"namespace { asm(".irp p,x\n.endr"); }"#,
        r#"extern "C" { asm(".irp p,x\n.endr"); }"#,
    ] {
        let why = asked("asm-makes", "", &inside(text)).unwrap_err();
        assert!(why.starts_with("no key says whether `legacy::"), "{text}: {why}");
        assert!(why.ends_with("` moves: ContentKeyed"), "{text}: {why}");
    }
    let made = r#"asm(".irp p,x\n.endr");"#;
    let global = format!("namespace legacy {{ int f(); }}\n{made}\n");
    assert_eq!(told("asm-global", "", &global), [moved.clone(), vec![], vec![]]);
    let main = "#include \"m.h\"\nnamespace legacy { int g(); }\n";
    let [namespaces, stays, retained] = told("asm-read-only", &inside(made), main);
    assert_eq!((namespaces, stays.len(), retained), (moved, 2, vec![]), "{stays:?}");
}

/// WP-1047. A namespace that nothing moves in is one stay, the outermost one. One that a
/// part of moves is none, and an unnamed one is none.
#[test]
fn wp1047_a_namespace_that_stays_whole_is_one_stay() {
    let header = "namespace legacy {
namespace whole { namespace in { int a(); } namespace { int b; } }
namespace part { int c(); namespace in { int d(); } }
namespace { int e; namespace in { int f; } }
}\n";
    let main = "#include \"m.h\"
namespace legacy { namespace part { int g(); } }
int legacy::whole::in::a() { return 0; }\n";
    let moved = vec!["Namespace legacy".to_owned()];
    let stays = [
        "Namespace legacy::whole",
        "Function legacy::part::c()",
        "Namespace legacy::part::in",
        "Var legacy::(anonymous namespace)::e",
        "Var legacy::(anonymous namespace)::in::f",
    ];
    assert_eq!(told("whole", header, main), [moved, stays.map(str::to_owned).to_vec(), vec![]]);

    // An owned `using enum` is on no list and goes with its namespace.
    let main = "#include \"m.h\"
namespace legacy { namespace whole { using enum E; } }\n";
    let header = "namespace legacy { enum class E { a }; namespace whole { int w(); } }\n";
    let stays = ["Enum legacy::E", "Function legacy::whole::w()"];
    let [_, told, _] = told("divided", header, main);
    assert_eq!(told, stays);
}

/// The move of `a.cpp` with nothing kept in an owned file, or why there is none. `m.h` alone is
/// read-only.
fn judged(tag: &str, header: &str, main: &str) -> Result<(), String> {
    let scratch = Scratch::in_test_root_or_temp(&format!("wp1100-{tag}")).unwrap();
    let files = [("m.h", header.as_bytes()), ("a.cpp", main.as_bytes())];
    let tree = Tree::new(&scratch, "case", &files).unwrap();
    let observer = tree.observer("a.cpp", "gnu++23", &[]);
    let of = |unit: &Unit<'_>| {
        let (ast, sm) = (unit.ast(), unit.sm());
        let path = |f: FileId| sm.file_name(f).as_bytes().to_vec();
        let input = Input { ast, sm, subject_path: &path, inclusions: unit.inclusions() };
        let dependency = |f: FileId| sm.file_name(f).ends_with("m.h");
        let read_only = ReadOnly::new(&dependency);
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let mut dropped = BTreeMap::new();
        with_judged_move(unit, &input, &rule, &[], read_only, &mut dropped, |_| ())
            .map_err(|no| no.why)
    };
    tree.parse(&observer, &recorded(), of).unwrap().1.unwrap()
}

/// WP-1100, `spec/landed/migrate/WP-956.md`. A read-only specialization in an unnamed namespace
/// is on the list of what stays. The front end takes the list if the template stays too, and
/// refuses it if the template moves. In a named namespace it takes both.
#[test]
fn wp1100_a_specialization_in_an_unnamed_namespace_stays_only_with_its_template() {
    let template = "template <class T> struct Tag { static int v() { return 1; } };";
    let special = "template <> struct Tag<int> { static int v() { return 7; } };";
    for (tag, name) in [("unnamed", ""), ("named", "in ")] {
        let inside = |text: &str| format!("namespace legacy {{ namespace {name}{{ {text} }} }}\n");
        let user = "namespace legacy { int use() { return 7; } }\n";
        let both = format!("{}{}", inside(template), inside(special));
        let main = format!("#include \"m.h\"\n{user}");
        assert_eq!(judged(&format!("{tag}-stays"), &both, &main), Ok(()), "{tag}");

        let main = format!("{}#include \"m.h\"\n{user}", inside(template));
        let parted = judged(&format!("{tag}-parted"), &inside(special), &main);
        if name.is_empty() {
            let why = parted.unwrap_err();
            let words = "InvalidRetainedSpecialization: `legacy::(anonymous namespace)::Tag<int>`";
            assert!(why.starts_with(&format!("{REFUSED_MOVE}{words}, at ")), "{why}");
            assert!(why.ends_with("m.h:1"), "{why}");
        } else {
            assert_eq!(parted, Ok(()));
        }
    }
}
