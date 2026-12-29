//! Texts that give an object the name `_ZN6legacy1fEv` when an operand is
//! printed into them. `has_linker_text` should count each of them.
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
fn zz_an_operand_and_the_text_make_the_name() {
    let missed: Vec<&str> = [
        // The operand prints `_`; quotes or a dialect stand before the `Z`.
        r#""\"%c0\" \"ZN6legacy1fEv\"""#,
        r#""%c0{Z|Z}N6legacy1fEv""#,
        r#""%c0{Z}N6legacy1fEv""#,
        r#""{%c0|x}ZN6legacy1fEv""#,
    ]
    .into_iter()
    .filter(|text| {
        let asm = format!(".quad {}", &text[1..]);
        let source = format!("extern \"C\" void _();\nvoid g() {{ asm(\"{asm} :: \"i\"(_)); }}\n");
        !has_text(&source)
    })
    .collect();
    assert!(missed.is_empty(), "not counted: {missed:?}");
}

#[test]
fn zz_operands_print_the_prefix() {
    for source in [
        "extern \"C\" void _Z();\nvoid g() { asm(\".quad %c0N6legacy1fEv\" :: \"i\"(_Z)); }\n",
        "extern \"C\" void _(); extern \"C\" void Z();\n\
         void g() { asm(\".quad %c0%c1N6legacy1fEv\" :: \"i\"(_), \"i\"(Z)); }\n",
    ] {
        assert!(has_text(source), "{source}");
    }
}
