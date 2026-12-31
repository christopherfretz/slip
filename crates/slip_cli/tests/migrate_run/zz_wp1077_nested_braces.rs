//! Probe: the braces of a nested namespace, written by two macros in the file that
//! opens the root. The run publishes. Without the `enclosing[i].is_none()` condition
//! of the macro-brace arm in the fold it keeps the root (`macro_body`).
use super::wp571_split::migrate_limited;
use super::*;

#[test]
fn zz_wp1077_nested_braces_of_two_macros_move_with_the_root() {
    let main = "#define OPEN namespace a {\n#define CLOSE }\nnamespace legacy {\nOPEN\n\
                int one() { return 1; }\nCLOSE\n}\nint main() { return legacy::a::one() - 1; }\n";
    let options = ["--judged-control", "--outcome-digest", "only"];
    let run =
        migrate_limited("3", &["-std=c++23"], "zz-wp1077-nested", main, &[], "", &options);
    assert_eq!((run.code, run.stop()), (0, "refusal_free"), "{:?}", run.summary);
    assert!(run.patch.contains("+namespace acme {"), "{}", run.patch);
}
