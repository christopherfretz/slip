//! Known wrong at this head: a weak default of `legacy::f` is replaced by a
//! strong definition under its linkage name in a reader that no edit reaches.
//! The name is the declaration's, not a string of the record. The image
//! returns 1 where the sources return 7. The `plain` twin, with no `alias`,
//! is published by the base too.
use super::wp623_unedited::{Files, UNDECIDED, both_gccs, judge};

const MOVES: &str = "namespace legacy { __attribute__((weak)) int f() { return 1; } int v = 0; }\n\
     int other();\nint main() { return legacy::f() + legacy::v + other(); }\n";

#[test]
fn zz_known_wrong_alias_under_the_mangled_name() {
    for (tag, define) in [
        (
            "attribute",
            "extern \"C\" int mine() { return 7; }\n\
             extern \"C\" __attribute__((alias(\"mine\"))) int _ZN6legacy1fEv();\n",
        ),
        ("plain", "extern \"C\" int _ZN6legacy1fEv() { return 7; }\n"),
    ] {
        let r = format!("{UNDECIDED}{define}int other() {{ return 0; }}\n");
        let files: Files<'_> = &[("m.cpp", MOVES), ("r.cpp", &r)];
        let run = judge(&format!("zz-alias-{tag}"), "c++17", files, &[]);
        run.published();
        assert_eq!(run.unchanged(), (1, vec!["r.cpp"]), "{tag}");
        run.post();
        run.linked(&[], &both_gccs(), |tree, code| {
            let value = if tree == "src" { 7 } else { 1 };
            assert_eq!(code, Ok(value), "{tag} {tree}");
        });
    }
}
