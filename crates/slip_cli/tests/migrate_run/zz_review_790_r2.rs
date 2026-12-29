//! Review probes of WP-950, round 2. The `zz_typed_` and `zz_report_` tests fail
//! at 0a0b14e422ce. The `zz_guard_` tests pass there and each fails when its
//! guard in `control/conflicts.rs` is weakened.
use super::conflict_list::{STANDARDS, items};
use super::look_past::{CLASS, listed, run};
use super::*;

const TYPES: &str = "#pragma once\n#define TY T\nnamespace old { struct T { int n; }; }\n\
                     namespace neu { struct T { int n; }; }\n";

fn classes(list: &Value) -> Vec<&str> {
    items(list).iter().map(|item| get_str(item, "class").unwrap()).collect()
}

/// The source types agree with those of the destination. Only the patch, which
/// cannot spell the macro, makes them differ.
#[test]
fn zz_typed_a_type_written_wrong_is_no_collision() {
    let programs = [
        ("var", "extern old::T x;", "inline TY x{1};"),
        ("return", "old::T f(int);", "inline TY f(int) { return {1}; }"),
        ("typedef", "using A = old::T;", "typedef TY A;"),
        ("declaration", "old::T f(int);", "TY f(int);"),
    ];
    for standard in STANDARDS {
        for (tag, theirs, own) in programs {
            let taken = format!("{TYPES}namespace neu {{ {theirs} }}\n");
            let main = format!(
                "#include \"dep/neu.h\"\nnamespace old {{ {own} }}\nint main() {{ return 0; }}\n"
            );
            let root = test_root(&format!("zz-typed-{tag}-{standard}"));
            let (_, _, list, out) = run(&root, &main, &[("dep/neu.h", &taken)], standard, &[]);
            let list = list.unwrap_or_else(|| panic!("{tag}: {out}"));
            assert!(!classes(&list).contains(&CLASS), "{tag}: {list:?}");
        }
    }
}

/// Both declarations are the mover's own: one entity, no collision.
#[test]
fn zz_guard_a_mover_does_not_collide_with_itself() {
    let main = "#include \"dep/neu.h\"\nnamespace old { T f(int); \
                inline TY f(int) { return {1}; } }\nint main() { return 0; }\n";
    let root = test_root("zz-guard-own");
    let (_, _, list, out) = run(&root, main, &[("dep/neu.h", TYPES)], "c++17", &[]);
    let list = list.unwrap_or_else(|| panic!("{out}"));
    assert_eq!(classes(&list), ["spelling"], "{list:?}");
}

/// One error, two keys: one collides and one is written wrong. Both are listed.
#[test]
fn zz_guard_a_collision_hides_no_name_written_wrong() {
    let both = "#pragma once\n#define PARAM T\n#define TWO(N) inline int N(int) { return 1; } \
                inline int N(PARAM) { return 2; }\n";
    let taken = "#pragma once\nnamespace old { struct T { int n; }; }\n\
                 namespace neu { struct T { int n; }; TWO(f) }\n";
    let main = "#include \"def.h\"\n#include \"dep/neu.h\"\nnamespace old { TWO(f) }\n\
                int main() { return 0; }\n";
    let root = test_root("zz-guard-two");
    let files = [("def.h", both), ("dep/neu.h", taken)];
    let (list, _) = listed(&root, main, &files, "c++17", &[]);
    let mut found = classes(&list);
    found.sort_unstable();
    assert_eq!(found, [CLASS, "spelling"], "{list:?}");
}

/// With `--placement-assumptions` the counts of the summary are those of the
/// plan that was proposed.
#[test]
fn zz_report_the_assumption_counts_are_those_of_the_first_plan() {
    let taken = "#pragma once\nnamespace neu { struct V { int v; }; }\n";
    let main = "#include \"dep/neu.h\"\ninline int plain_func() { return 1; }\n\
                #ifndef WP217_ALIAS\n#define WP217_ALIAS plain_func\n#endif\n\
                inline int use_alias() { return WP217_ALIAS(); }\n\
                #ifdef WP217_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n\
                #define WRAP }\nWRAP\n#endif\n\
                namespace old {\nstruct V { int v; };\nint move() { return 1; }\n}\n\
                int main() { return old::move() + use_alias() - 2; }\n";
    let counted = |most: &str| {
        let root = test_root(&format!("zz-report-{most}"));
        let more = ["--placement-assumptions", "--look-past", most];
        let (_, summary, _, _) = run(&root, main, &[("dep/neu.h", taken)], "c++17", &more);
        format!("{:?}", get_field(&summary, "assumptions").unwrap())
    };
    assert_eq!(counted("2"), counted("0"));
}
