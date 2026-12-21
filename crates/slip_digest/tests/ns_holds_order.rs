//! `E(k)` does not depend on the order the walk meets a namespace's
//! members (WP-141's ruling on the one predicate: a view exists iff a
//! member of that ownership exists, decided from the declarations of the
//! image, never from what the walk keyed so far; `Walk::ns_holds`).
//!
//! The post-image of `relocate legacy => :: acme`, where a dependency's
//! `legacy` never migrates and a dependency opens `acme`: the owned `acme` (keyed `legacy` in its owned
//! view) and `using namespace legacy;`, which names only the dependency's
//! part of the key `legacy`. Written in two orders, the member's opening
//! before the directive and after it: the directive's unit is the same,
//! and in both it is the part the rule leaves.

use std::collections::BTreeMap;

use slip_digest::{Detail, Input, Options, Output, ReadOnly, ReadOnlyFiles};
use slip_kiln::kiln::source::FileId;
use slip_model::Digest;
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::transform::Ownership;

/// The dependency's `legacy`, read-only, which never migrates, and its
/// `acme`, which the owned part moves into (so `acme` has two view keys).
const DEP: &str = "namespace legacy { struct Old {}; }\nnamespace acme { struct Dep {}; }\n";
/// The same without the dependency's `acme` (the original form): no
/// namespace has two view keys, and the key `legacy` is held by two
/// namespace entities (Addendum 3).
const DEP_NO_ACME: &str = "namespace legacy { struct Old {}; }\n";
/// The owned part moved into `acme`.
const MEMBER: &str = "namespace acme { int g(int); }\n";
/// The directive that names `legacy`.
const DIRECTIVE: &str = "using namespace legacy;\n";

const ROOT: &str = "/case";

fn table() -> RuleTable {
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    };
    RuleTable::new(vec![rule]).expect("one rule")
}

/// Digests `main.cpp` = `#include "dep.h"` then `body`, `dep.h`
/// read-only, under the rule.
fn digest(dep: &str, body: &str) -> Output {
    digest_with(dep, body, false)
}

/// [`digest`], counting the rule's use when `rule_use` (WP-255: the moved
/// declarations of Kiln's witness query are the entities a rule made).
fn digest_with(dep: &str, body: &str, rule_use: bool) -> Output {
    with_input(dep, body, rule_use, slip_digest::digest)
}

fn with_input<R>(
    dep: &str,
    body: &str,
    rule_use: bool,
    run: impl FnOnce(&Input<'_>, &Options<'_>) -> R,
) -> R {
    let main = format!("#include \"dep.h\"\n{body}");
    let files = [("main.cpp", main.as_str()), ("dep.h", dep)];
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    let extra = slip_kiln::snippet::Extra::default();
    let table = table();
    slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let path = |f: FileId| paths.get(f.index()).cloned().unwrap_or_default();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let o = Ownership {
            owned: vec![ROOT.as_bytes().to_vec()],
            readonly: vec![format!("{ROOT}/dep.h").into_bytes()],
            rebuilt: Vec::new(),
        };
        let subject = |f| {
            let p = (input.subject_path)(f);
            if p.is_empty() { p } else { [format!("{ROOT}/").as_bytes(), &p].concat() }
        };
        let ro = ReadOnlyFiles::new(Some(&o), input.sm, &subject);
        let options = Options {
            rules: &table,
            read_only: ReadOnly::files(&ro),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
        };
        run(&input, &options)
    })
    .unwrap_or_else(|e| panic!("does not parse: {e}"))
}

/// The `(name, digest)` of every unit whose name says it is a
/// using-directive.
fn directives(out: &Output) -> Vec<(String, Digest)> {
    let names: BTreeMap<Digest, String> = out.names.iter().cloned().collect();
    let mut v: Vec<(String, Digest)> = out
        .digests
        .groups
        .iter()
        .flat_map(|g| g.units.iter().flatten())
        .filter_map(|u| {
            let n = names.get(&u.key)?;
            n.contains("using_directive").then(|| (n.clone(), u.digest))
        })
        .collect();
    v.sort();
    v
}

/// The directive's unit in both orders, over `dep`: the same, and the
/// part the rule leaves in both.
fn same_in_both_orders(dep: &str) {
    let member_first = digest(dep, &format!("{MEMBER}{DIRECTIVE}"));
    let directive_first = digest(dep, &format!("{DIRECTIVE}{MEMBER}"));
    let a = directives(&member_first);
    let b = directives(&directive_first);
    assert_eq!(a.len(), 1, "one directive: {a:?}");
    // Teeth: the directive is not whole for `legacy` (the owned part of
    // the key is acme's), in either order, the one that meets the
    // directive before the member included.
    for (name, _) in a.iter().chain(&b) {
        assert!(name.contains("the part the rule leaves"), "a part in both orders: {name}");
    }
    assert_eq!(a, b, "the directive's unit is the same in both orders");
}

#[test]
fn e_k_does_not_depend_on_the_order_of_members() {
    same_in_both_orders(DEP);
}

// The original form, without the dependency's `acme`: under Addendum 2's
// image-wide guard the directive was plain here (no namespace has two
// view keys), for the wrong reason; by key (Addendum 3) the key `legacy`
// is held by two namespaces, so it is the part the rule leaves.
#[test]
fn e_k_does_not_depend_on_the_order_of_members_one_view_key_each() {
    same_in_both_orders(DEP_NO_ACME);
}

// WP-144 amendment 2: two using-declarations in two namespaces, each
// naming the other's namespace, walked in both orders produce one answer
// (probe writing reads neither `ns_table` nor a namespace's own key).
#[test]
fn wp144_mutual_using_declarations_order_independent() {
    let rules = RuleTable::new(vec![
        Rule {
            parent: Parent::Root,
            kind: KeyKind::Namespace,
            name: Name::Identifier(b"a".to_vec()),
            disc: None,
            to_parent: Parent::Root,
            to_name: Name::Identifier(b"old_a".to_vec()),
        },
        Rule {
            parent: Parent::Root,
            kind: KeyKind::Namespace,
            name: Name::Identifier(b"b".to_vec()),
            disc: None,
            to_parent: Parent::Root,
            to_name: Name::Identifier(b"old_b".to_vec()),
        },
    ])
    .expect("two rules");
    let run_order = |src: &str| -> Output {
        let files = [("main.cpp", src)];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let extra = slip_kiln::snippet::Extra::default();
        slip_kiln::snippet::parse_with(&snippet, &extra, |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let paths: Vec<Vec<u8>> =
                p.sm.file_ids()
                    .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                    .collect();
            let path = |f: FileId| paths.get(f.index()).cloned().unwrap_or_default();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            // Resolve the unruled keys of the two existing using-declarations
            // and the existing members so both orders list the exact same entries.
            let plain = slip_digest::records::records(
                &input,
                &RuleTable::empty(),
                ReadOnly::EVERY_FILE,
                &[],
                &[],
                &[],
            )
            .unwrap();
            let key_of = |name: &str| -> Digest {
                plain.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("no {name}")).id
            };
            let mut existing = vec![key_of("a::ex_a()"), key_of("b::ex_b()")];
            existing.sort();
            let mut existing_local = vec![
                slip_model::declared::ExistingLocal {
                    key: key_of("a::<using b::ex_b>"),
                    file: b"main.cpp".to_vec(),
                },
                slip_model::declared::ExistingLocal {
                    key: key_of("b::<using a::ex_a>"),
                    file: b"main.cpp".to_vec(),
                },
            ];
            existing_local.sort();
            let options = Options {
                rules: &rules,
                read_only: ReadOnly::NO_FILE,
                existing: &existing,
                existing_local: &existing_local,
                existing_openings: &[],
                detail: Detail::All,
                names: true,
                rule_use: true,
                reach_net: false,
                tokens: &[],
                owned_lists: false,
            };
            slip_digest::digest(&input, &options)
        })
        .unwrap_or_else(|e| panic!("does not parse: {e}"))
    };
    let ab = "namespace a { int ex_a(); int mv_a(); }\n\
              namespace b { int ex_b(); int mv_b(); }\n\
              namespace a { using b::ex_b; }\n\
              namespace b { using a::ex_a; }\n";
    let ba = "namespace b { int ex_b(); int mv_b(); }\n\
              namespace a { int ex_a(); int mv_a(); }\n\
              namespace b { using a::ex_a; }\n\
              namespace a { using b::ex_b; }\n";
    let out_ab = run_order(ab);
    let out_ba = run_order(ba);
    assert_eq!(out_ab.digests, out_ba.digests);
    assert_eq!(out_ab.names, out_ba.names);
    assert_eq!(out_ab.existing_use, out_ba.existing_use);
    assert_eq!(out_ab.existing_use.existing, vec![0, 1]);
    assert_eq!(out_ab.existing_use.local, vec![0, 1]);
}

/// WP-223: `existing_openings` passes `key_agreement`, gives `acme` both
/// unmapped (`acme`) and mapped (`legacy`) namespace units while keeping moved
/// `acme::f()` mapped (`legacy::f()`), and is inert when no rule matches `acme`.
#[test]
fn wp223_existing_openings_key_agreement_and_inertness() {
    use slip_model::declared::ExistingOpening;

    let rules = RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    }])
    .unwrap();
    let inert_rules = RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"other_dest".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"other_src".to_vec()),
    }])
    .unwrap();

    let src = "namespace acme {}\nnamespace acme { inline int f() { return 1; } }\n";
    let snippet = slip_kiln::snippet::Snippet {
        files: &[("main.cpp", src)],
        main: "main.cpp",
        include: &[],
        std: "c++20",
    };
    slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let plain = slip_digest::records::records(
            &input,
            &RuleTable::empty(),
            ReadOnly::EVERY_FILE,
            &[],
            &[],
            &[],
        )
        .unwrap();
        let acme_id = plain.iter().find(|r| r.name == "acme").expect("acme").id;
        let openings = [ExistingOpening { key: acme_id, file: b"main.cpp".to_vec() }];

        // 1. `key_agreement` (forward vs reverse + counterfactual oracle) passes.
        slip_digest::records::key_agreement(&input, &rules, ReadOnly::NO_FILE, &[], &[], &openings)
            .expect("existing_openings passes key_agreement");

        // 2. Under `inert_rules` (matches nothing), digests equal empty table's.
        let empty_out = slip_digest::digest(
            &input,
            &Options {
                rules: &RuleTable::empty(),
                read_only: ReadOnly::NO_FILE,
                existing: &[],
                existing_local: &[],
                existing_openings: &[],
                detail: Detail::All,
                names: true,
                rule_use: false,
                reach_net: false,
                tokens: &[],
                owned_lists: false,
            },
        );
        let inert_out = slip_digest::digest(
            &input,
            &Options {
                rules: &inert_rules,
                read_only: ReadOnly::NO_FILE,
                existing: &[],
                existing_local: &[],
                existing_openings: &openings,
                detail: Detail::All,
                names: true,
                rule_use: false,
                reach_net: false,
                tokens: &[],
                owned_lists: false,
            },
        );
        assert_eq!(inert_out.digests, empty_out.digests);
        assert_eq!(inert_out.names, empty_out.names);
    })
    .expect("snippet parses");
}

/// WP-223 FR1 MF1 (kills M5: `has_existing_opening_res` probe abort returning
/// `(false, None)`): a 205-deep nested empty namespace inside `acme` exceeds
/// `DEPTH_LIMIT = 200` inside `has_existing_opening_res` -> `probe_u` aborts
/// with `TOO_DEEP`. With `existing = []` (so `listed_res` short-circuits), ONLY
/// `has_existing_opening_res` probes `n205`. Its abort cause must propagate via
/// `stays_cause` up to `acme` (making `acme` indeterminate with `TOO_DEEP`),
/// and `key_agreement` (counterfactual `probe_override` oracle) must pass.
#[test]
fn wp223_m5_existing_opening_probe_abort_fail_closed() {
    std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(|| {
            use std::fmt::Write as _;

            use slip_model::declared::ExistingOpening;

            let rules = RuleTable::new(vec![Rule {
                parent: Parent::Root,
                kind: KeyKind::Namespace,
                name: Name::Identifier(b"acme".to_vec()),
                disc: None,
                to_parent: Parent::Root,
                to_name: Name::Identifier(b"legacy".to_vec()),
            }])
            .unwrap();

            // Depth 0: `acme`; depths 1..=205: `n1`..`n205` (exceeds DEPTH_LIMIT = 200;
            // C++17 nested namespace syntax avoids deep parser recursion).
            let mut src = String::from("namespace acme");
            for i in 1..=205 {
                let _ = write!(src, "::n{i}");
            }
            src.push_str(" {}\n");

            let files = [("main.cpp", src.as_str())];
            let snippet = slip_kiln::snippet::Snippet {
                files: &files,
                main: "main.cpp",
                include: &[],
                std: "c++20",
            };
            slip_kiln::snippet::parse_with_tables(
                &snippet,
                &slip_kiln::snippet::Extra::default(),
                |p| {
                    assert_eq!(p.errors, 0, "{}", p.diagnostics);
                    let path =
                        |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                    let input = Input {
                        ast: p.ast,
                        sm: p.sm,
                        subject_path: &path,
                        inclusions: Some(p.inclusions()),
                    };
                    // Non-empty `existing_openings` (dummy key, `existing` empty) turns on
                    // `has_existing_opening_res` without triggering `listed_res`.
                    let openings =
                        [ExistingOpening { key: Digest([0xAB; 32]), file: b"main.cpp".to_vec() }];

                    // 1. Counterfactual `probe_override` oracle (`key_agreement`) passes.
                    slip_digest::records::key_agreement(
                        &input,
                        &rules,
                        ReadOnly::NO_FILE,
                        &[],
                        &[],
                        &openings,
                    )
                    .expect("deep existing_openings passes counterfactual probe_override oracle");

                    // 2. Normal walk MUST propagate `TOO_DEEP` from the aborted deep
                    //    opening probe up through `stays_cause` to `acme` (depth 0),
                    //    marking `acme`'s unit indeterminate (`flag` set).
                    let out = slip_digest::digest(
                        &input,
                        &Options {
                            rules: &rules,
                            read_only: ReadOnly::NO_FILE,
                            existing: &[],
                            existing_local: &[],
                            existing_openings: &openings,
                            detail: Detail::All,
                            names: true,
                            rule_use: false,
                            reach_net: false,
                            tokens: &[],
                            owned_lists: false,
                        },
                    );
                    let names: BTreeMap<Digest, String> = out.names.iter().cloned().collect();
                    let acme_unit = out
                        .digests
                        .groups
                        .iter()
                        .flat_map(|g| g.units.iter().flatten())
                        .find(|u| names.get(&u.key).is_some_and(|n| n == "acme"))
                        .expect("depth-0 acme must have a unit");
                    assert!(
                        acme_unit.flags & slip_model::digests::Unit::INDETERMINATE != 0,
                        "aborted probe in has_existing_opening_res must mark acme indeterminate (kills M5)"
                    );
                },
            )
            .expect("deep snippet parses");
        })
        .expect("spawn deep thread")
        .join()
        .expect("deep thread panicked");
}

/// WP-223 FR1 MF2 (kills M7: `member: [stays, false]` -> `[listed, false]` in
/// `ns_refs.rs`): an empty pre-existing `namespace acme {}` (via
/// `existing_openings`) into which `legacy::f()` moves MUST set `holds[0] = true`
/// so that an owned whole-namespace reference (`namespace A = acme;`,
/// `using namespace acme;`) records a surplus reference (`namespace_surplus`)
/// and `acme` enters `E(U(acme))`.
#[test]
fn wp223_m7_existing_opening_sets_holds0_for_surplus_and_ek() {
    use slip_model::agreement::Surplus;
    use slip_model::declared::ExistingOpening;

    let rules = RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    }])
    .unwrap();

    let src = "namespace acme {}\n\
               namespace acme { inline int f() { return 1; } }\n\
               namespace A = acme;\n\
               namespace other { using namespace acme; }\n";
    let snippet = slip_kiln::snippet::Snippet {
        files: &[("main.cpp", src)],
        main: "main.cpp",
        include: &[],
        std: "c++20",
    };
    slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let plain = slip_digest::records::records(
            &input,
            &RuleTable::empty(),
            ReadOnly::EVERY_FILE,
            &[],
            &[],
            &[],
        )
        .unwrap();
        let acme_id = plain.iter().find(|r| r.name == "acme").expect("acme").id;
        let openings = [ExistingOpening { key: acme_id, file: b"main.cpp".to_vec() }];

        let out = slip_digest::digest(
            &input,
            &Options {
                rules: &rules,
                read_only: ReadOnly::NO_FILE,
                existing: &[],
                existing_local: &[],
                existing_openings: &openings,
                detail: Detail::All,
                names: true,
                rule_use: true,
                reach_net: false,
                tokens: &[],
                owned_lists: false,
            },
        );
        // Both `namespace A = acme;` and `using namespace acme;` target `acme`
        // holding both its pre-existing unmapped opening (`holds[0]`) and its
        // moved mapped member `f()` (`holds[1]`), so `surplus` MUST report 2.
        assert_eq!(
            out.namespace_surplus,
            vec![Surplus { rule: 0, references: 2 }],
            "existing_openings must set holds[0] so whole-ns references record surplus (kills M7)"
        );
    })
    .expect("snippet parses");
}

fn digest_target(target: &'static str, rules: &RuleTable, dep: &str, main: &str) -> Output {
    let extra =
        slip_kiln::snippet::Extra { target: Some(target), ..slip_kiln::snippet::Extra::default() };
    let files = [("main.cpp", main), ("dep.h", dep)];
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let path = |f: FileId| paths.get(f.index()).cloned().unwrap_or_default();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let o = Ownership {
            owned: vec![ROOT.as_bytes().to_vec()],
            readonly: vec![format!("{ROOT}/dep.h").into_bytes()],
            rebuilt: Vec::new(),
        };
        let subject = |f| {
            let p = (input.subject_path)(f);
            if p.is_empty() { p } else { [format!("{ROOT}/").as_bytes(), &p].concat() }
        };
        let ro = ReadOnlyFiles::new(Some(&o), input.sm, &subject);
        slip_digest::records::key_agreement(&input, rules, ReadOnly::files(&ro), &[], &[], &[])
            .expect("target snippet passes key_agreement");
        let options = Options {
            rules,
            read_only: ReadOnly::files(&ro),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
        };
        slip_digest::digest(&input, &options)
    })
    .unwrap_or_else(|e| panic!("does not parse: {e}"))
}

fn std_to_acme_table() -> RuleTable {
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"std".to_vec()),
    };
    RuleTable::new(vec![rule]).expect("one rule")
}

/// WP-251: Kiln's `AArch64` `hidden_namespace(tu, "std")` (around `std::__va_list`,
/// every declaration implicit) is omitted from `ns_table` and `E(k)` so it does not
/// falsely split `std` under an unrelated namespace relocation rule. Runs with an
/// explicit `AArch64` target so it kills M1 on every host architecture, while real
/// split namespaces (`legacy` / `acme`) still receive `Ref::part` and `part_name`.
#[test]
fn wp251_aarch64_hidden_std_namespace_does_not_split_std() {
    let rules = table();
    // 1. Unsplit `std` (read-only header + TU-scope directive + alias + directive inside `acme`):
    //    no part label and no `NamespacePart` note.
    let out = digest_target(
        "aarch64-unknown-linux-gnu",
        &rules,
        "namespace std { int abs(int); }\n",
        "#include \"dep.h\"\n\
         using namespace std;\n\
         namespace s = std;\n\
         namespace acme { using namespace std; int g() { return abs(-1) + s::abs(-2); } }\n",
    );
    let dirs = directives(&out);
    assert_eq!(dirs.len(), 2, "two directives: {dirs:?}");
    for (name, _) in &dirs {
        assert!(!name.contains("the part the rule"), "std must not get a part: {name}");
    }
    assert!(
        out.namespace_parts.is_empty(),
        "std must have no namespace_parts: {:?}",
        out.namespace_parts
    );

    // 2. Real split `legacy` beside `std`: `std` stays plain while `legacy` STILL gets `part`.
    let split = digest_target(
        "aarch64-unknown-linux-gnu",
        &rules,
        "namespace std { int abs(int); }\nnamespace legacy { struct Old {}; }\n",
        "#include \"dep.h\"\n\
         using namespace std;\n\
         using namespace legacy;\n\
         namespace acme { int g() { return abs(-1); } }\n",
    );
    let split_dirs = directives(&split);
    assert_eq!(split_dirs.len(), 2, "two directives: {split_dirs:?}");
    assert!(
        split_dirs.iter().any(|(n, _)| n == "<using_directive std>"),
        "std stays plain: {split_dirs:?}"
    );
    assert!(
        split_dirs.iter().any(|(n, _)| n == "<using_directive legacy (the part the rule leaves)>"),
        "split legacy keeps part label: {split_dirs:?}"
    );
    assert_eq!(split.namespace_parts.len(), 1, "{:?}", split.namespace_parts);
    assert_eq!(split.namespace_parts[0].missing[0].0, "acme");

    // 3. `new int` before owned `namespace std`: implicit_std is extended by the written `std`,
    //    while AArch64's hidden `__va_list` `std` is skipped, so `std` still has no part.
    let new_before = digest_target(
        "aarch64-unknown-linux-gnu",
        &rules,
        "namespace unrelated { int u(); }\n",
        "#include \"dep.h\"\n\
         int *p = new int;\n\
         namespace std { int f(); }\n\
         using namespace std;\n\
         namespace acme { int g() { return f(); } }\n",
    );
    let nb_dirs = directives(&new_before);
    assert_eq!(nb_dirs.len(), 1, "{nb_dirs:?}");
    assert_eq!(nb_dirs[0].0, "<using_directive std>");
    assert!(new_before.namespace_parts.is_empty(), "{:?}", new_before.namespace_parts);
}

/// WP-251 FR1 F2: explicit `x86_64` counterpart — `std` stays plain and real split
/// `legacy` still receives `(the part the rule leaves)` on `x86_64-unknown-linux-gnu`.
#[test]
fn wp251_x86_64_std_plain() {
    let rules = table();
    let out = digest_target(
        "x86_64-unknown-linux-gnu",
        &rules,
        "namespace std { int abs(int); }\n",
        "#include \"dep.h\"\n\
         using namespace std;\n\
         namespace s = std;\n\
         namespace acme { using namespace std; int g() { return abs(-1) + s::abs(-2); } }\n",
    );
    let dirs = directives(&out);
    assert_eq!(dirs.len(), 2, "two directives: {dirs:?}");
    for (name, _) in &dirs {
        assert!(!name.contains("the part the rule"), "std must not get a part: {name}");
    }
    assert!(out.namespace_parts.is_empty(), "{:?}", out.namespace_parts);

    let split = digest_target(
        "x86_64-unknown-linux-gnu",
        &rules,
        "namespace std { int abs(int); }\nnamespace legacy { struct Old {}; }\n",
        "#include \"dep.h\"\n\
         using namespace std;\n\
         using namespace legacy;\n\
         namespace acme { int g() { return abs(-1); } }\n",
    );
    let split_dirs = directives(&split);
    assert!(
        split_dirs.iter().any(|(n, _)| n == "<using_directive std>"),
        "std stays plain: {split_dirs:?}"
    );
    assert!(
        split_dirs.iter().any(|(n, _)| n == "<using_directive legacy (the part the rule leaves)>"),
        "split legacy keeps part label: {split_dirs:?}"
    );
    assert_eq!(split.namespace_parts.len(), 1, "{:?}", split.namespace_parts);
    assert_eq!(split.namespace_parts[0].missing[0].0, "acme");
}

/// WP-251 FR1 F1 (kills M3 on both `AArch64` and `x86_64`): when `int *p = new int;`
/// creates `implicit_std` BEFORE a read-only `dep.h` opens `namespace std`, the written
/// opening extends `implicit_std`, so `std` is NOT all-implicit and MUST stay in `E(K_std)`.
/// Under `relocate std => ::acme`, an untouched `using namespace std;` (without
/// `using namespace acme;`) must still be labeled `(the part the rule leaves)` missing `acme`.
#[test]
fn wp251_implicit_std_extended_by_written_std_stays_in_e_k() {
    let rules = std_to_acme_table();
    for target in ["aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu"] {
        let out = digest_target(
            target,
            &rules,
            "namespace std { int abs2(int); int f(long); }\n",
            "int *p = new int;\n\
             #include \"dep.h\"\n\
             namespace acme { int mine(); int f(int); }\n\
             using namespace std;\n\
             int u() { return acme::mine() + abs2(1) + acme::f(1); }\n",
        );
        let dirs = directives(&out);
        assert!(
            dirs.iter().any(|(n, _)| n == "<using_directive std (the part the rule leaves)>"),
            "{target}: extended implicit_std must stay in E(K_std) (kills M3): {dirs:?}"
        );
        assert_eq!(out.namespace_parts.len(), 1, "{target}: {:?}", out.namespace_parts);
        assert_eq!(out.namespace_parts[0].missing[0].0, "acme", "{target}");
    }
}

/// WP-515. Rule-use counting leaves the ordinary occurrence list alone.
/// Only the verifier asks for the lookup evidence, with or without placement.
#[test]
fn wp515_occurrence_evidence_belongs_to_the_verify_walk() {
    let routed = "namespace legacy { struct Old {}; }\nnamespace acme { struct Dep {}; }\n\
                  namespace legacy { using namespace acme; }\n";
    let body = format!("{MEMBER}{DIRECTIVE}int u() {{ return g(1); }}\n");
    let off = digest(routed, &body);
    with_input(routed, &body, true, |input, options| {
        let counted = slip_digest::digest_kept(input, options, &[]);
        assert_eq!(off.directives, counted.directives);
        let mut verified = slip_digest::nominations::post_image(input, options, &[], None);
        let placed = slip_digest::records::digest_with_placement(
            input,
            options,
            &[],
            None,
            &mut slip_digest::records::Placement::default(),
            None,
        );
        assert_eq!(verified, placed);
        let mut witnesses = 0;
        for occurrence in verified.directives.values_mut().flatten().flatten() {
            witnesses += usize::from(occurrence.evidence.take().is_some());
        }
        assert_eq!(witnesses, 1);
        assert_eq!(verified, counted);
    });
}

/// WP-255: Kiln's witnesses of a directive whose reading is a part of its
/// namespace, with the entities the rule made as the moved declarations.
/// Nothing looks a moved declaration up through `using namespace legacy;`:
/// clear. A lookup through it that reaches the owned `acme` (through the
/// dependency's own directive) has a witness, a template's definition-time
/// one included. A lookup Kiln cannot answer exactly never clears.
#[test]
fn wp255_nomination_witnesses_are_kiln_s_answer() {
    use slip_digest::NominationWitnesses;
    let answer = |dep: &str, body: &str| {
        let out = digest_with(dep, body, true);
        let dirs = directives(&out);
        let parted: Vec<_> =
            dirs.iter().filter(|(n, _)| n.contains("the part the rule leaves")).collect();
        assert_eq!(parted.len(), 1, "{dirs:?}");
        let names: BTreeMap<Digest, String> = out.names.iter().cloned().collect();
        let answers: Vec<_> = out
            .nomination_witnesses
            .iter()
            .filter(|(k, _)| names.get(k).is_some_and(|n| n.contains("the part the rule leaves")))
            .map(|(_, a)| a.clone())
            .collect();
        assert_eq!(answers.len(), 1, "{:?}", out.nomination_witnesses);
        // The pairing input of verify: the directive's scope and nominee.
        assert!(
            out.directive_nominees.iter().any(|(_, n)| n == "\0legacy"),
            "{:?}",
            out.directive_nominees
        );
        answers.into_iter().next().unwrap()
    };
    let clear = answer(DEP, &format!("{MEMBER}{DIRECTIVE}int u() {{ return acme::g(1); }}\n"));
    assert_eq!(clear, NominationWitnesses::Clear);
    let routed = "namespace legacy { struct Old {}; }\nnamespace acme { struct Dep {}; }\n\
                  namespace legacy { using namespace acme; }\n";
    let witnessed = answer(routed, &format!("{MEMBER}{DIRECTIVE}int u() {{ return g(1); }}\n"));
    assert!(matches!(witnessed, NominationWitnesses::Witnessed(n) if n > 0), "{witnessed:?}");
    let dependent = answer(
        routed,
        &format!("{MEMBER}{DIRECTIVE}template <class T> int u(T t) {{ return g(t); }}\n"),
    );
    assert!(matches!(dependent, NominationWitnesses::Witnessed(n) if n > 0), "{dependent:?}");
    // A defaulted comparison's member lookup reaches the moved `operator==`
    // through the directive and records no candidates: Kiln cannot answer.
    let defaulted = answer(
        routed,
        "struct V { int x; };\n\
         namespace acme { constexpr bool operator==(V, long) { return false; } }\n\
         namespace other { struct W {}; constexpr bool operator==(W, W) { return true; } }\n\
         using namespace legacy;\n\
         struct P { other::W w; constexpr bool operator==(const P &) const = default; };\n\
         static_assert(P{} == P{});\n",
    );
    assert!(
        matches!(&defaulted, NominationWitnesses::Unknown(r) if !r.is_empty()),
        "{defaulted:?}"
    );
}

#[test]
fn wp466_created_forwarder_keys_match_the_mapped_declaration_and_shadow() {
    let files =
        [("main.cpp", "namespace acme { int f(int); } namespace legacy { using ::acme::f; }")];
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    slip_kiln::snippet::parse_with(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let input = Input {
            ast: p.ast,
            sm: p.sm,
            subject_path: &|_| b"/case/main.cpp".to_vec(),
            inclusions: Some(p.inclusions()),
        };
        let owned = Ownership { owned: vec![b"/case".to_vec()], readonly: vec![], rebuilt: vec![] };
        let ro = ReadOnlyFiles::new(Some(&owned), input.sm, input.subject_path);
        let records =
            slip_digest::records::records(&input, &table(), ReadOnly::files(&ro), &[], &[], &[])
                .unwrap();
        let function = records
            .iter()
            .find(|r| r.name == "acme::f(int)")
            .unwrap_or_else(|| panic!("{records:?}"));
        let Parent::Unit(ns) = slip_model::migrate::namespace_parent(&[b"legacy".to_vec()]) else {
            panic!()
        };
        let expected =
            slip_digest::forwarder_keys(ns, ns, &Name::Identifier(b"f".to_vec()), function.id);
        for key in expected {
            assert!(records.iter().any(|r| r.id == key), "{key} {records:?}");
        }
    })
    .unwrap();
}
