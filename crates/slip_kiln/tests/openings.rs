//! `slip_kiln::openings::written_inline` (WP-194 fix round 5, ruling 1; the
//! design revisit of 2026-11-30, §5): each arm, and the theorem the `Plain` arm
//! rests on (Kiln rejects `inline` on an extension of a non-inline namespace).

use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::openings::{WRITTEN_INLINE_QUERY, WrittenInline, written_inline};
use slip_kiln::snippet::{self, Snippet};

/// The answer for every namespace declaration named `name`, in declaration
/// order, and the unit's error count.
fn answers(src: &str, name: &str) -> (Vec<WrittenInline>, u32) {
    let files = [("main.cpp", src)];
    let snip = Snippet { files: &files, main: "main.cpp", include: &[], std: "c++20" };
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

const UNKNOWN: WrittenInline = WrittenInline::Unknown(WRITTEN_INLINE_QUERY);

#[test]
fn non_inline_entity_is_plain_at_every_opening() {
    let (a, errors) = answers("namespace n { int x; }\nnamespace n { int y; }\n", "n");
    assert_eq!(errors, 0);
    assert_eq!(a, vec![WrittenInline::Plain, WrittenInline::Plain]);
}

#[test]
fn inline_entity_first_opening_is_inline_extensions_unknown() {
    let (a, errors) = answers(
        "namespace o { inline namespace v { int x; }\nnamespace v { int y; }\ninline namespace v { int z; } }\n",
        "v",
    );
    assert_eq!(errors, 0);
    assert_eq!(a, vec![WrittenInline::Inline, UNKNOWN, UNKNOWN]);
}

/// The theorem behind `Plain`: an extension of a non-inline namespace written
/// `inline` is an error in Kiln, so no observer that folds can hold one.
#[test]
fn inline_on_an_extension_of_a_non_inline_namespace_is_a_kiln_error() {
    let (_, errors) = answers("namespace o { namespace v { }\ninline namespace v { } }\n", "v");
    assert!(errors > 0, "Kiln must reject `inline` on an extension of a non-inline namespace");
    // The nested form too (`namespace o::inline v`).
    let (_, errors) = answers("namespace o { namespace v { } }\nnamespace o::inline v { }\n", "v");
    assert!(errors > 0, "the nested form too");
}

/// A header a macro writes reads the same: the answer is the records', not the
/// bytes'.
#[test]
fn macro_written_headers_read_the_records() {
    let (a, errors) = answers(
        "#define OPEN_I inline namespace v {\n#define OPEN namespace v {\n#define inline\nnamespace o { OPEN_I int x; }\nOPEN int y; }\n}\n",
        "v",
    );
    assert_eq!(errors, 0);
    // `#define inline` (empty) makes `OPEN_I` write a plain opening: the entity
    // is not inline, so both are `Plain` whatever the bytes say.
    assert_eq!(a, vec![WrittenInline::Plain, WrittenInline::Plain]);
    let (a, errors) = answers(
        "#define OPEN_I inline namespace v {\nnamespace o { OPEN_I int x; } }\nnamespace o::inline v { int y; }\n",
        "v",
    );
    assert_eq!(errors, 0);
    assert_eq!(a, vec![WrittenInline::Inline, UNKNOWN]);
}

#[test]
fn nested_form_first_opening_is_inline() {
    let (a, errors) = answers("namespace o::inline v { int x; }\nnamespace o::v { int y; }\n", "v");
    assert_eq!(errors, 0);
    assert_eq!(a, vec![WrittenInline::Inline, UNKNOWN]);
}
