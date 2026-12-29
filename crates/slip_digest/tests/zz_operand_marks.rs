//! A bar or a closing brace is the only thing beside the operand that joins it
//! with the rest of a name. `%|` is no such case: Kiln refuses the escape, in a
//! template too, so only a direct test of the private scan can hold its skip.
use slip_digest::{Input, has_linker_text};
use slip_kiln::snippet::{Snippet, parse};

fn has_text(source: &str) -> bool {
    let files = [("main.cpp", source)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[], std: "c++17" };
    parse(&snippet, |unit| {
        assert_eq!(unit.errors, 0, "{source}\n{}", unit.diagnostics);
        let path = |_: slip_kiln::kiln::source::FileId| Vec::new();
        let (ast, sm) = (unit.ast, unit.sm);
        has_linker_text(&Input { ast, sm, subject_path: &path, inclusions: None })
    })
    .unwrap()
}

#[test]
fn zz_a_bar_or_a_closing_brace_alone_joins() {
    for template in ["{ %c0|x}ZN6legacy1fEv", "{ %c0}ZN6legacy1fEv", "{x| %c0}ZN6legacy1fEv"] {
        let source = format!(
            "extern \"C\" void _();\nvoid g() {{ asm(\".quad {template}\" :: \"i\"(_)); }}\n"
        );
        assert!(has_text(&source), "{source}");
    }
}

#[test]
fn zz_the_front_end_refuses_percent_bar() {
    for source in [
        "void g() { asm(\"nop a%|\" :: \"i\"(1)); }\n",
        "template <int N> void g() { asm(\"nop a%|\" :: \"i\"(N)); }\n",
    ] {
        let files = [("main.cpp", source)];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[], std: "c++17" };
        let errors = parse(&snippet, |unit| unit.errors).unwrap();
        assert_ne!(errors, 0, "{source}");
    }
}
