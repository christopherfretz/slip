//! WP-805 (`spec/landed/migrate/WP-805.md`): an entity of the destination keeps the
//! using-directives of a run as written only if an owned file defines it. What an owned
//! file only declares does not: the image is proposed, and verify decides about it.
//!
//! C++17, C++20 and C++23, the judged engine and the site ladders. The values are those
//! of GCC 13, GCC 14 and Clang 19.
use super::wp630_flipped_value::hand_image;
use super::wp630_kiln_pin::{ENGINE, LADDERS};
use super::wp630_known_base::{both_gcc, migrated_with};
use super::wp636_stays::refused_an_image;
use super::*;
use slip_model::migrate::{ExistingFact, FACT_KIND_EXISTING, FactBlob};
use slip_model::{Plan, Shard};
use std::collections::BTreeSet;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const MODES: [(&str, &[&str]); 2] = [("engine", ENGINE), ("ladders", LADDERS)];
const INCLUDE: &str = "#include \"dep/dep.h\"\n";
const MOVER: &str = "namespace legacy { inline int mover() { return 0; } }\n";
const DIRECTIVE: &str = "using namespace legacy;\n";
const PAIR: &str = "+using namespace legacy; using namespace ::acme;\n";
const RETARGET: &str = "+using namespace acme;\n";
const STAYS: &str = "namespace legacy { int stays(); }\n";
const CALL: &str = "namespace legacy { seven &g(long); }\n";
const SIZEOF: &str = "int main() { return sizeof(g(0)) + mover(); }\n";
const TYPES: &str = "typedef char five[5];\ntypedef char seven[7];\nstruct X {};\n";

/// The first image is accepted, and its directive names the destination: nothing defines
/// the owned entity, or only a dependency does. The last two rows are controls and end
/// so without the rule too: a unit that reads the dependency's definition does not own
/// the class, and a specialization is no entity of its own here.
#[test]
fn wp805_an_owned_declaration_keeps_no_directive() {
    let gcc = both_gcc();
    let with = |text: &str| format!("{text}{STAYS}");
    for (name, dependency, owned, value, directive) in [
        ("class", with(""), "struct S;", "7", PAIR),
        (
            "every-kind",
            with(""),
            "enum E : int; int f(int); extern int x; template <class T> struct Q; \
             template <class T> int q(T);",
            "7",
            PAIR,
        ),
        ("no-stayer", String::new(), "struct S;", "7", RETARGET),
        ("read", with("namespace acme { struct S { int v; }; }\n"), "struct S;", "7", PAIR),
        (
            "specialization",
            with("namespace acme { template <class T> struct Info; }\n"),
            "template <> struct Info<int> { static int v() { return 7; } };",
            "acme::Info<int>::v()",
            PAIR,
        ),
    ] {
        let source = format!(
            "{INCLUDE}namespace acme {{ {owned} }}\n{MOVER}{DIRECTIVE}\
             int main() {{ return mover() + {value}; }}\n"
        );
        for standard in STANDARDS {
            for (mode, options) in MODES {
                let tag = format!("wp805-{name}-{mode}-{standard}");
                let (patch, report, summary, values) =
                    migrated_with(&gcc, &tag, standard, options, &source, &dependency);
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
                wp343_verified(&tag, &report, &patch);
                assert_eq!(get_u64(&summary, "judge_rounds"), Some(1), "{tag}: {patch}");
                assert!(patch.contains(directive), "{tag}: {patch}");
                assert_eq!(values, [vec![7; gcc.len() + 1], vec![7; gcc.len() + 1]], "{tag}");
            }
        }
    }
}

/// One unit reads the dependency's definition, the other only a forward declaration of
/// its own. That declaration kept the directives of both units, and the second unit's
/// then named a namespace that was gone (`expected namespace name`).
///
/// The rule reads what the store holds: the row of the second unit says that the class is
/// only declared, and a second run over the same store ends alike.
#[test]
fn wp805_a_unit_that_reads_only_the_declaration_keeps_no_directive() {
    let first = format!(
        "{INCLUDE}namespace acme {{ struct S; }}\n{MOVER}{DIRECTIVE}\
         int main() {{ return mover() + 7; }}\n"
    );
    let second = format!(
        "namespace acme {{ struct S; }}\nnamespace legacy {{ inline int other() {{ return 0; }} }}\n\
         {DIRECTIVE}int second(acme::S *) {{ return other(); }}\n"
    );
    let dependency = format!("namespace acme {{ struct S {{ int v; }}; }}\n{STAYS}");
    let files =
        [("a.cpp", first.as_str()), ("b.cpp", second.as_str()), ("dep/dep.h", dependency.as_str())];
    for standard in STANDARDS {
        for (mode, options) in MODES {
            let tag = format!("wp805-second-unit-{mode}-{standard}");
            let root = test_root(&tag);
            let run = || {
                let (patch, report, summary) = wp343_run_standard(
                    &root,
                    &tag,
                    standard,
                    &files,
                    &["a.cpp", "b.cpp"],
                    true,
                    None,
                    options,
                    &|src, vfs| {
                        let (main, program) = (src.join("a.cpp"), src.join("program"));
                        for vfs in [None, Some(vfs)] {
                            assert_eq!(clang_runs_standard(standard, &main, &program, vfs), 7);
                        }
                    },
                );
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
                wp343_verified(&tag, &report, &patch);
                assert_eq!(get_u64(&summary, "judge_rounds"), Some(1), "{tag}: {patch}");
                assert!(patch.contains(PAIR) && patch.contains(RETARGET), "{tag}: {patch}");
                (patch, only_declared(&root.join("migrate-store")))
            };
            let once = run();
            assert_eq!(once.1, [("acme::S".to_owned(), true)], "{tag}");
            assert_eq!(run(), once, "{tag}: the second run");
        }
    }
}

/// Every entity of the destination in the facts of a run's store, and whether its file
/// only declares it.
fn only_declared(store: &Path) -> Vec<(String, bool)> {
    let store = Store::open(store, Access::Shared).unwrap();
    let mut said = BTreeSet::new();
    for id in store.find_plan("").unwrap() {
        let plan = Plan::from_bytes(&store.read_plan(&id).unwrap().unwrap()).unwrap();
        for observer in &plan.observers {
            let Some(bytes) = store.read_shard(&id, Phase::Map, 0, &observer.id).unwrap() else {
                continue;
            };
            let shard = Shard::from_bytes(&bytes).unwrap();
            for id in shard.facts.iter().flat_map(|facts| &facts.blobs) {
                let blob = FactBlob::from_bytes(&store.read_blob(id).unwrap().unwrap()).unwrap();
                let Some(row) = blob.row(FACT_KIND_EXISTING) else { continue };
                let fact = ExistingFact::from_bytes(row).unwrap();
                let entries = fact.program_wide.into_iter().chain(fact.local);
                said.extend(entries.map(|e| (e.name, e.declared_only)));
            }
        }
    }
    said.into_iter().collect()
}

/// The twin that the rule is for: an owned file defines `acme::g(int)`, and the call finds
/// the dependency's `legacy::g(long)`. The directive stays as written, the mover moves,
/// and the image returns 7 as before. With the directive edited it returns 5.
#[test]
fn wp805_an_owned_definition_keeps_the_directive() {
    the_twin_keeps_its_directive("twin", "inline int g(int) { return 5; }");
}

/// The same where the file declares the function again after its definition: the last
/// declaration does not decide.
#[test]
fn wp805_a_definition_that_is_declared_again_keeps_the_directive() {
    the_twin_keeps_its_directive("again", "inline int g(int) { return 5; } int g(int);");
}

fn the_twin_keeps_its_directive(name: &str, owned: &str) {
    let gcc = both_gcc();
    let dependency = "namespace legacy { inline int g(long) { return 7; } }\n";
    let source = format!(
        "{INCLUDE}namespace acme {{ {owned} }}\n{MOVER}{DIRECTIVE}\
         int main() {{ return g(0) + mover(); }}\n"
    );
    for standard in STANDARDS {
        for (mode, options) in MODES {
            let tag = format!("wp805-{name}-{mode}-{standard}");
            let (patch, _, summary, values) =
                migrated_with(&gcc, &tag, standard, options, &source, dependency);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            assert!(patch.contains(&format!("\n {DIRECTIVE}")), "{tag}: {patch}");
            assert!(patch.contains("+namespace acme { inline int mover()"), "{tag}: {patch}");
            assert_eq!(values, [vec![7; gcc.len() + 1], vec![7; gcc.len() + 1]], "{tag}");
        }
        let tag = format!("wp805-{name}-{standard}");
        let (verdict, findings, values) = hand_image(&gcc, &tag, standard, &source, dependency);
        assert_eq!(values, vec![5; gcc.len() + 1], "{tag}: the edit changes the value");
        assert_eq!(verdict, "not_verified", "{tag}: {findings:?}");
    }
}

/// A definition in a namespace nested in the destination keeps the directive as written,
/// although a directive that names the destination cannot reach it. The directive then
/// names only what stays in `legacy`, and the image is accepted by its outcome. Where the
/// nested class is only declared, the directive is paired. An unnamed namespace keeps the
/// directive in both cases: its implicit using-directive counts as a definition.
#[test]
fn wp805_a_definition_in_a_nested_namespace_keeps_the_directives() {
    let gcc = both_gcc();
    for (name, nested, kept) in [
        ("nested", "namespace detail { struct Z {}; }", true),
        ("nested-declared", "namespace detail { struct Z; }", false),
        ("unnamed", "namespace { struct Z {}; }", true),
        ("unnamed-declared", "namespace { struct Z; }", true),
    ] {
        let source = format!(
            "{INCLUDE}namespace acme {{ struct S; {nested} }}\n{MOVER}{DIRECTIVE}\
             int main() {{ return mover() + 7; }}\n"
        );
        for standard in STANDARDS {
            for (mode, options) in MODES {
                let tag = format!("wp805-{name}-{mode}-{standard}");
                let (patch, report, summary, values) =
                    migrated_with(&gcc, &tag, standard, options, &source, STAYS);
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
                if kept {
                    let observers = get_field(&report, "observers").unwrap();
                    assert_eq!(get_u64(observers, "verified_by_outcome"), Some(1), "{tag}");
                } else {
                    wp343_verified(&tag, &report, &patch);
                }
                assert!(patch.contains("+namespace acme { inline int mover()"), "{tag}: {patch}");
                assert_eq!(patch.contains(&format!("\n {DIRECTIVE}")), kept, "{tag}: {patch}");
                assert_eq!(patch.contains(PAIR), !kept, "{tag}: {patch}");
                assert_eq!(values, [vec![7; gcc.len() + 1], vec![7; gcc.len() + 1]], "{tag}");
            }
        }
    }
}

/// Wrong twins: the owned function is declared and never defined, and it wins the name
/// once the directive reaches it. An unevaluated operand needs no definition, so the
/// program links and returns 5 in place of 7 with every compiler. No rule keeps the
/// directive here. Verify refuses the engine's image and the one written by hand, and
/// nothing is published.
#[test]
fn wp805_an_owned_declaration_that_wins_a_name_is_not_published() {
    nothing_is_published(&[
        ("call", CALL, "five &g(int);", SIZEOF),
        ("template", CALL, "template <class T> five &g(T);", SIZEOF),
        (
            "dependent",
            CALL,
            "five &g(int);",
            "template <class T> int f(T t) { return sizeof(g(t)); }\n\
             int main() { return f(0) + mover(); }\n",
        ),
        (
            "detected",
            "",
            "five &k(int);",
            "template <class T> auto f(T t, int) -> decltype(k(t), 5) { return 5; }\n\
             template <class T> int f(T, ...) { return 7; }\n\
             int main() { return f(0, 0) + mover(); }\n",
        ),
    ]);
}

/// The same where the name is not an operand of `sizeof` in a body.
#[test]
fn wp805_an_owned_declaration_that_wins_elsewhere_is_not_published() {
    nothing_is_published(&[
        (
            "noexcept",
            "namespace legacy { int n(long); }\n",
            "int n(int) noexcept;",
            "int main() { return (noexcept(n(0)) ? 5 : 7) + mover(); }\n",
        ),
        (
            "operator",
            "namespace legacy { seven &operator+(X, long); }\n",
            "five &operator+(X, int);",
            "int main() { return sizeof(X{} + 0) + mover(); }\n",
        ),
        (
            "address",
            "namespace legacy { int a(long); }\n",
            "int a(int);",
            "seven &pick(int (*)(long));\nfive &pick(int (*)(int));\n\
             int main() { return sizeof(pick(a)) + mover(); }\n",
        ),
        (
            "default-argument",
            CALL,
            "five &g(int);",
            "int f(int x = sizeof(g(0))) { return x; }\nint main() { return f() + mover(); }\n",
        ),
        (
            "member-initializer",
            CALL,
            "five &g(int);",
            "struct M { int x = sizeof(g(0)); };\nint main() { return M{}.x + mover(); }\n",
        ),
    ]);
}

/// A name, what the dependency adds, what the owned file declares in the destination,
/// and the rest of the program.
fn nothing_is_published(programs: &[(&str, &str, &str, &str)]) {
    let gcc = both_gcc();
    let row = |value| vec![value; gcc.len() + 1];
    for (name, dependency, owned, body) in programs {
        let dependency = format!("{TYPES}{STAYS}{dependency}");
        let source = format!("{INCLUDE}namespace acme {{ {owned} }}\n{MOVER}{DIRECTIVE}{body}");
        for standard in STANDARDS {
            for (mode, options) in MODES {
                let tag = format!("wp805-wrong-{name}-{mode}-{standard}");
                let (patch, _, summary, values) =
                    migrated_with(&gcc, &tag, standard, options, &source, &dependency);
                assert_eq!(patch, "", "{tag}: published");
                assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{tag}");
                assert_eq!(values, [row(7), row(7)], "{tag}");
                if mode == "engine" {
                    refused_an_image(&tag, &summary);
                }
            }
            let tag = format!("wp805-wrong-{name}-{standard}");
            let (verdict, findings, values) =
                hand_image(&gcc, &tag, standard, &source, &dependency);
            assert_eq!(values, row(5), "{tag}: the edit changes the value");
            assert_eq!(verdict, "not_verified", "{tag}: {findings:?}");
        }
    }
}
