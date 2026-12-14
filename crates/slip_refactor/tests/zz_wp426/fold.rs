// Review probes: the cause a macro_body refusal reports for shapes the
// Rule M cut cannot take.

use super::*;

#[test]
fn zz_wp426_whole_namespace_from_one_invocation_cause() {
    let fixture = Fixture::build(
        "zz-wp426-whole-invocation",
        &[
            ("m.h", "#define DEF namespace legacy { int mover = 1; }\n"),
            ("a.cpp", "#include \"m.h\"\nDEF\n"),
        ],
        &[("a.cpp", &[])],
    );
    let folded = fixture.fold_default();
    eprintln!("zz whole-invocation pins={:?}\nnotes={:#?}", folded.macro_block_pins, folded.notes);
    assert!(!folded.macro_block_pins.is_empty());
}

#[test]
fn zz_wp426_conditional_definition_fold() {
    let m = "#pragma once\n#ifdef ALT\n#define OPEN namespace legacy { namespace a {\n#else\n#define OPEN namespace legacy { namespace b {\n#endif\n#define CLOSE } }\n";
    let body = "#pragma once\n#include \"m.h\"\nOPEN\ninline int keep() { return 1; }\ninline int move_me() { return 2; }\nCLOSE\n";
    let fixture = Fixture::build(
        "zz-wp426-cond-fold",
        &[("m.h", m), ("body.h", body), ("a.cpp", "#include \"body.h\"\n"), ("b.cpp", "#include \"body.h\"\n")],
        &[("a.cpp", &["-DALT"]), ("b.cpp", &[] as &[&str])],
    );
    let folded = fixture.fold_default();
    eprintln!("zz cond-fold pins={:?}\nnotes={:#?}", folded.macro_block_pins, folded.notes);
}
