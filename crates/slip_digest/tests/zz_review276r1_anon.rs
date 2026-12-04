//! Review 276 r1 probe (zz): the shape WP-4263 Stage 2 populates
//! (`kiln/tests/conformance/temp.deduct/local-anon-class-template-mangle-ir.cpp`
//! cases 1-2: a typedef-named unnamed local class in a FUNCTION TEMPLATE whose
//! member is instantiated before the typedef name binds). clang keeps `1L`
//! for non-template functions, so `tables::wp4263_anon_window_tags_are_empty_in_the_front_end`
//! (a non-template `local_tags`) cannot see Stage 2 populate the table.

use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

#[test]
fn zz_review276r1_anon_window_template_shape() {
    let source = r"
        template <class U> int take(U u) { return u.g(); }
        template <class T> int ta() {
            typedef struct { T g() { return T(); } } L;
            typedef struct { int g() { return 1; } } N;
            return L{}.g() + take(N{});
        }
        int use_tags() { return ta<int>(); }
    ";
    let files = [("tags.cpp", source)];
    let snippet = Snippet { files: &files, main: "tags.cpp", include: &[], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        eprintln!("ZZ-ANON empty={}", p.ast.templates.anon_window_tags_empty());
    })
    .expect("parse");
}
