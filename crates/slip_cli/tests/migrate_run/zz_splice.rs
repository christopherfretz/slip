//! A name that the text for the assembler makes by printing an operand.
use super::wp623_unedited::{Files, UNDECIDED, judge};

const MOVES: &str = "namespace legacy { int f() { return 7; } }\nint other();\n\
                     int main() { return legacy::f() + other(); }\n";

/// The reader: `other` is 0 while something has the name `@` spells.
fn reader(decl: &str, name: &str, operands: &str) -> String {
    format!(
        "{UNDECIDED}{decl}\nextern \"C\" long in_r;\nint other() {{\n\
         asm(\".weak {name}\\n.pushsection .data\\n.balign 8\\n.globl in_r\\n\
         in_r: .quad {name}\\n.popsection\" : : {operands});\n\
         return in_r ? 0 : 1; }}\n"
    )
}

/// Wanted: the reader is judged, as the twin whose text has the whole name.
/// The values show why: a published image returns 8 and the sources return 7.
fn check(tag: &str, r: &str) {
    let files: Files<'_> = &[("m.cpp", MOVES), ("r.cpp", r)];
    for standard in ["c++17", "c++23"] {
        let run = judge(tag, standard, files, &[]);
        assert_eq!(run.rejected(), ["r.cpp"], "{standard}");
        assert_eq!(run.unchanged(), (0, vec![]), "{standard}");
    }
}

#[test]
fn zz_splice_one_operand_prints_the_prefix() {
    check("zz-one", &reader("extern \"C\" void _Z();", "%c0N6legacy1fEv", "\"S\"(_Z)"));
}

#[test]
fn zz_splice_two_operands_print_the_prefix() {
    check(
        "zz-two",
        &reader(
            "extern \"C\" void _(); extern \"C\" void Z();",
            "%c0%c1N6legacy1fEv",
            "\"S\"(_), \"S\"(Z)",
        ),
    );
}

/// Control: one operand prints only `_`, which the list has.
#[test]
fn zz_splice_control_operand_prints_underscore() {
    check("zz-ctl", &reader("extern \"C\" void _();", "%c0ZN6legacy1fEv", "\"S\"(_)"));
}
