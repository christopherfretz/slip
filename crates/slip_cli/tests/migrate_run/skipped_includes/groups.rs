//! Groups of a read-only header that an owned macro skips
//! (`spec/verify.md` §2.1 rule (2), WP-710). A library build without the
//! macro enters them. In the closed world that build is a reader of the run
//! or does not exist, so the group stops no reader and is listed. Whether the
//! change itself turns a group on or off is decided by the reader's two images
//! in both worlds.
use super::*;

const CAUSE: &str = "ownership/skipped-group-reads-owned-macro";

/// The library: `z()` is 1, and 90 where the group brings `dep/k9.h` in.
const K9: &str = "#undef DEP_K\n#define DEP_K 90\n";
const Z: &str = "#ifndef DEP_K\n#define DEP_K 1\n#endif\n\
                 namespace dep { inline int z() { return DEP_K; } }\n";

/// A program whose reader defines `macros` before the read-only header of
/// `group`, and calls the library and what moves.
fn reader(macros: &str, group: &str) -> Program<'static> {
    let main = format!(
        "#include \"own/own.h\"\n{macros}#include \"dep/dep.h\"\n\
         int main() {{ return legacy::size(1) + dep::z(); }}\n"
    );
    let mut program = library("")
        .with("code/m.cpp", &main)
        .with("dep/dep.h", &format!("#pragma once\n{group}{Z}"))
        .with("dep/dep.cpp", "#include \"dep/dep.h\"\nint dep_unit() { return dep::z(); }\n")
        .with("dep/k9.h", K9);
    program.library = Some(&[]);
    program
}

/// The openers the summary lists as let through for the reader `first`: line,
/// column, answer.
pub(super) fn groups<'s>(summary: &'s Value, first: &str) -> Vec<(u64, u64, &'s str)> {
    let said = summary.get("skipped_includes").and_then(|s| s.get("groups"));
    let rows = said.and_then(Value::as_array).unwrap_or_default();
    rows.iter()
        .map(|row| {
            assert!(get_str(row, "file").unwrap().ends_with("/dep/dep.h"), "{row:?}");
            assert!(get_str(row, "first").unwrap().ends_with(first), "{row:?}");
            let number = |name| get_u64(row, name).unwrap();
            assert_eq!(number("observers"), 1, "{row:?}");
            (number("line"), number("column"), get_str(row, "answer").unwrap())
        })
        .collect()
}

/// The programs whose group stays as it is: the name, the program, the line
/// of the opener. Each has the value 5 before and after.
fn unchanged() -> Vec<(&'static str, Program<'static>, u64)> {
    let include = "#include \"dep/k9.h\"\n#endif\n";
    vec![
        (
            "group-flag",
            reader("#define OWN_LITE 1\n", &format!("#ifndef OWN_LITE\n{include}")).full(),
            2,
        ),
        (
            "group-else",
            reader(
                "#define OWN_LITE 1\n",
                &format!("#ifdef OWN_LITE\n#define DEP_LITE 1\n#else\n{include}"),
            ),
            4,
        ),
        (
            "group-derived",
            reader(
                "#define OWN_LITE 1\n",
                &format!(
                    "#ifdef OWN_LITE\n#define DEP_LITE 1\n#endif\n#ifndef DEP_LITE\n{include}"
                ),
            ),
            5,
        ),
        (
            "group-level",
            reader("#define OWN_LEVEL 3\n", &format!("#if OWN_LEVEL < 3\n{include}")),
            2,
        ),
    ]
}

#[test]
fn a_group_that_an_owned_macro_skips_is_published_and_listed() {
    for (name, mut program, line) in unchanged() {
        for listed in [false, true] {
            program.listed = listed;
            let name = format!("{name}-{}", if listed { "all" } else { "one" });
            program.every(&name, &[], |what, did| {
                did.is_published(what, (5, 5));
                assert_eq!(groups(&did.summary, "/m.cpp"), [(line, 1, "closed world")], "{what}");
                let said = format!("/dep/dep.h:{line}:1 turns on an owned macro in 1 observer(s)");
                assert!(did.text.contains(&said), "{what}: {}", did.text);
                did.rests_on_the_declaration(what, 1, 0);
                // It is not a row the gate had to carry.
                assert_eq!(get_u64(&did.summary, "carried_pending_count"), Some(0), "{what}");
            });
        }
    }
}

#[test]
fn a_group_that_an_owned_macro_skips_stops_a_judged_reader_open_world() {
    for (name, program, line) in unchanged() {
        program.every(&format!("{name}-open"), OPEN, |what, did| {
            assert!(groups(&did.summary, "/m.cpp").is_empty(), "{what}");
            did.rests_on_the_declaration(what, 0, 0);
            let carried = did.summary.get("carried_pending").and_then(Value::as_array).unwrap();
            let [row] = carried else { panic!("{what}: {carried:?}") };
            assert_eq!(get_u64(row.get("place").unwrap(), "line"), Some(line), "{what}");
            assert!(format!("{row:?}").contains(CAUSE), "{what}: {row:?}");
            if judged(what) {
                did.is_withheld(what, "base_verified", None);
            } else {
                // The ordinary mode carries a group the change leaves alone.
                did.has_value(what, (5, 5));
            }
        });
    }
}

/// The programs whose macro has the name that moves for its value: the group
/// is off for `legacy` and on for `acme`. Each has the value 5, and 94 with the
/// group.
fn named_by_the_macro() -> Vec<(&'static str, Program<'static>)> {
    let include = "#include \"dep/k9.h\"\n#endif\n";
    let named = "#ifndef OWN_NS\n#define OWN_NS none\n#endif\n";
    let paste = "#define DEP_C2(a, b) a##b\n#define DEP_C(a, b) DEP_C2(a, b)\n\
                 #define legacy_LITE 1\n";
    let text = "#define DEP_S2(x) #x\n#define DEP_S(x) DEP_S2(x)\n";
    let uses = "#define OWN_NS legacy\ninline int w() { return OWN_NS::size(2); }\n";
    vec![
        (
            "group-paste",
            reader(uses, &format!("{paste}{named}#if !DEP_C(OWN_NS, _LITE)\n{include}")).full(),
        ),
        (
            "group-operand",
            reader(uses, &format!("{text}{named}#include DEP_S(dep/OWN_NS.h)\n"))
                .with("dep/legacy.h", "")
                .with("dep/none.h", K9)
                .with("dep/acme.h", K9),
        ),
    ]
}

/// The reader's two images differ where the macro is rewritten, in both
/// worlds. The ladders keep the macro and publish the rest in the closed
/// world; the other modes publish nothing.
#[test]
fn a_macro_that_names_the_namespace_is_not_rewritten_past_its_group() {
    for (name, mut program) in named_by_the_macro() {
        for listed in [false, true] {
            program.listed = listed;
            let name = format!("{name}-{}", if listed { "all" } else { "one" });
            for options in [&[], OPEN] {
                program.every(&name, options, |what, did| {
                    if options.is_empty() && what.contains(LADDERS[0]) {
                        did.is_published(what, (5, 5));
                        assert!(!did.patch.contains("+#define OWN_NS"), "{what}: {}", did.patch);
                    } else {
                        assert!(did.after.is_none(), "{what}: {}", did.patch);
                        assert!(did.before.iter().all(|&v| v == 5), "{what}");
                    }
                });
            }
        }
    }
}

/// The run rewrites `OWN_CALL`, whose value decides the group: `acme` as its
/// second token turns it on, `legacy` off.
#[test]
fn a_change_that_turns_a_group_on_or_off_is_never_published_with_another_value() {
    let macros = "#define OWN_CALL legacy::size\n\
                  inline int w() { return OWN_CALL(2); }\n";
    for (name, on) in [("group-turned-on", "acme"), ("group-turned-off", "legacy")] {
        let group = format!(
            "#define DEP_P2(a, b, ...) b\n#define DEP_P(...) DEP_P2(__VA_ARGS__)\n\
             #ifndef OWN_CALL\n#define OWN_CALL none::none\n#endif\n\
             #define {on} ~, 1,\n#if DEP_P(OWN_CALL, 0, 0)\n#undef {on}\n\
             #include \"dep/k9.h\"\n#endif\n#undef {on}\n"
        );
        let mut program = reader(macros, &group).full();
        for listed in [false, true] {
            program.listed = listed;
            let name = format!("{name}-{}", if listed { "all" } else { "one" });
            for options in [&[], OPEN] {
                program.every(&name, options, |what, did| {
                    if let Some(after) = &did.after {
                        assert_eq!(*after, did.before, "{what}: {}", did.patch);
                    }
                });
            }
        }
    }
}
