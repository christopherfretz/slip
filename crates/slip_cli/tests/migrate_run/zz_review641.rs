//! Review probes for WP-801.
use super::*;

/// The call is written through an alias of the old root, `legacy::al::take<T>(v)`
/// with `namespace legacy { namespace al = ::acme; }`, and finds the function of
/// the destination. The plan offers an edit there, so the readers with a
/// selective move still state the set and `c.cpp` does not: the engine loses the
/// run as it did for a kept call. The ladders publish, with the text kept.
#[test]
fn zz_limit_a_call_that_the_plan_edits_still_keeps_the_patch_back() {
    let own = format!("{TOKEN}namespace al = ::acme;\n");
    let go = format!("}}\nnamespace user {{ {}", GO.replace("acme::take", "legacy::al::take"));
    let program = Program::new("zz-edit-alias", TAKE, &own, &go)
        .with("m.cpp", MAIN.replace("legacy::go", "user::go"));
    let published = In(&[("struct Token", "acme"), ("int go(", "user")]);
    program.ends(ALL, [Nothing("gate_rejected"), published]);
}

/// Only `i.cpp` sees `legacy::take`, before it reads the caller, and only it
/// makes the instance. 8, and 17 if all of it moves.
#[test]
fn zz_a_better_function_that_only_the_instantiating_unit_sees_is_not_reached() {
    let go = GO.replace("take<T>", "take");
    let program = Program::new("zz-only-fn", TAKE, TOKEN, &go).elsewhere().with(
        "i.cpp",
        format!(
            "#include \"t.h\"\nnamespace legacy {{ {PLAIN} }}\n#include \"a.h\"\n\
             int three(int k) {{ legacy::Token t{{k}}; return legacy::go(t); }}\n"
        ),
    );
    program.by_hand(ALL, Some(17));
    let all_stay = In(&[("struct Token", "legacy"), ("int go(", "legacy")]);
    program.ends(ALL, [TOKEN_ONLY, all_stay]);
}
