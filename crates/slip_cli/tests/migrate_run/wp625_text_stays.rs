//! WP-625 (`spec/landed/migrate/WP-625.md`, "A refused name in a `using enum` or a
//! `static_assert`"): the declaration whose text cannot be edited stays, as a class
//! or a function would, and everything else moves.
use super::wp625_single_sites::{
    APART, HELD, LADDERS, ORDINARY, OTHER, OTHER_MOVED, Ran, THIRD, UNRELATED, UNRELATED_MOVED,
    frozen_reader, ran, stale, verify_image,
};
use super::*;

const Q: &str = "namespace legacy { template <int N> struct Q { enum class E { ea = N }; }; }";
const Q_MOVED: &str = "namespace acme { template <int N> struct Q { enum class E { ea = N }; }; }";
const OUT_Q: &str = "namespace q { template <int N> struct Q { enum class E { ea = N }; }; }";
const USE: &str = "namespace q { template <int N> struct Q { enum class E { ea = N }; }; }\n\
                   #define USE using enum q::Q<DEPK()>::E;";
const ALL: &str = "#define ALL static_assert(DEPK() == 4);";
const ONE_TWO: &str = "legacy::one() + legacy::two()";

/// `a.cpp`: `setup`, then `block` and an unrelated function apart from it, and a
/// `main` that returns `result`.
fn source(setup: &str, block: &str, result: &str) -> String {
    format!(
        "#include \"dep/dep.h\"\n{setup}\n{APART}{block}\n{APART}{UNRELATED}\
         int main() {{ return {result}; }}\n"
    )
}

/// The run of `source(setup, block, result)`, which returns 4, with `dep` as the
/// read-only header.
fn text_run(
    tag: &str,
    run: (&[&str], &str),
    dep: &str,
    (setup, block, result): (&str, &str, &str),
) -> Ran {
    let main = source(setup, block, result);
    let files = [("dep/dep.h", dep), ("a.cpp", main.as_str()), ("b.cpp", OTHER)];
    ran(tag, run, &files, "", 4)
}

/// The form, `setup`, the block, the value of `main`, and the lines the edit writes of
/// the three.
type Form = (&'static str, &'static str, &'static str, &'static str, [&'static str; 3]);
const FORMS: [Form; 12] = [
    ("assert", "", "namespace legacy { static_assert(DEPK() == 4); }", "4", ["", "", ""]),
    (
        "assert-between",
        "",
        "namespace legacy { int one() { return 1; } static_assert(DEPK() == 4); int two() { return 3; } }",
        ONE_TWO,
        [
            "",
            "namespace acme { int one() { return 1; } } namespace legacy { static_assert(DEPK() == 4); } \
             namespace acme { int two() { return 3; } }",
            "int main() { return acme::one() + acme::two(); }",
        ],
    ),
    // The same text twice is one unit: both copies stay.
    (
        "assert-twice",
        "namespace legacy { static_assert(DEPK() == 4); int one() { return 4; } }",
        "namespace legacy { static_assert(DEPK() == 4); }",
        "legacy::one()",
        [
            "namespace acme { } namespace legacy { static_assert(DEPK() == 4); } namespace acme { int one() { return 4; } }",
            "",
            "int main() { return acme::one(); }",
        ],
    ),
    // A macro writes the whole text, so no edit cuts the block there.
    (
        "assert-macro",
        ALL,
        "namespace legacy { int one() { return 1; } ALL int two() { return 3; } }",
        ONE_TWO,
        ["", "", ""],
    ),
    (
        "enum",
        Q,
        "namespace legacy { using enum Q<DEPK()>::E; }",
        "4",
        [Q_MOVED, "namespace legacy { using enum ::acme::Q<DEPK()>::E; }", ""],
    ),
    (
        "enum-between",
        Q,
        "namespace legacy { int one() { return 1; } using enum Q<DEPK()>::E; int two() { return 3; } }",
        ONE_TWO,
        [
            Q_MOVED,
            "namespace acme { int one() { return 1; } } namespace legacy { using enum ::acme::Q<DEPK()>::E; } \
             namespace acme { int two() { return 3; } }",
            "int main() { return acme::one() + acme::two(); }",
        ],
    ),
    // The user of the name in the block stays with it.
    (
        "enum-used",
        Q,
        "namespace legacy { using enum Q<DEPK()>::E; int k() { return static_cast<int>(ea); } }",
        "legacy::k()",
        [
            Q_MOVED,
            "namespace legacy { using enum ::acme::Q<DEPK()>::E; int k() { return static_cast<int>(ea); } }",
            "",
        ],
    ),
    (
        "linkage",
        "",
        "namespace legacy { int one() { return 1; } extern \"C++\" { static_assert(DEPK() == 4); } int two() { return 3; } }",
        ONE_TWO,
        [
            "",
            "namespace acme { int one() { return 1; } } namespace legacy { extern \"C++\" { static_assert(DEPK() == 4); } } \
             namespace acme { int two() { return 3; } }",
            "int main() { return acme::one() + acme::two(); }",
        ],
    ),
    (
        "nested-name",
        "",
        "namespace legacy::in { int one() { return 4; } static_assert(DEPK() == 4); }",
        "legacy::in::one()",
        [
            "",
            "namespace acme::in { int one() { return 4; } } namespace legacy::in { static_assert(DEPK() == 4); } namespace acme::in { }",
            "int main() { return acme::in::one(); }",
        ],
    ),
    (
        "enum-inside",
        OUT_Q,
        "namespace legacy { namespace in { using enum q::Q<DEPK()>::E; } }",
        "static_cast<int>(legacy::in::ea)",
        ["", "", ""],
    ),
    (
        "unnamed",
        OUT_Q,
        "namespace legacy { namespace { using enum q::Q<DEPK()>::E; static_assert(DEPK() == 4); } }",
        "static_cast<int>(legacy::ea)",
        ["", "", ""],
    ),
    // A macro writes the `using enum` in a conditional group, where a cut before and after
    // it would do too.
    (
        "enum-macro-in-a-group",
        USE,
        "namespace legacy { int one() { return 1; }\n#if 1\nUSE\n#endif\nint two() { return 3; } }",
        ONE_TWO,
        ["", "", ""],
    ),
];

/// Each place of a refused name in the text of a `using enum` or a `static_assert` at
/// namespace scope: alone, between declarations that move, written twice or by a macro,
/// with a user, in a namespace inside the root and in an unnamed one. The text stays,
/// what surrounds it moves, and verify accepts the image.
#[test]
fn wp625_a_declaration_with_a_refused_name_stays_and_the_rest_moves() {
    for (form, setup, block, result, lines) in FORMS {
        for standard in ["c++17", "c++20", "c++23"] {
            if standard == "c++17" && format!("{setup}{block}").contains("using enum") {
                continue;
            }
            let tag = format!("text-{form}-{standard}");
            let ran = text_run(&tag, (ORDINARY, standard), HELD, (setup, block, result));
            assert_eq!(ran.frozen(), 0, "{tag}: {:?}", ran.summary);
            let [setup, block, main] = lines;
            let lines = [setup, block, UNRELATED_MOVED, main, OTHER_MOVED];
            let lines: Vec<&str> = lines.into_iter().filter(|l| !l.is_empty()).collect();
            ran.publishes(&tag, &lines);
        }
    }
}

/// Where the refused name has another unit to pin, the target of the declaration, the
/// name pins that alone, as before WP-625, and the declaration moves with its block.
#[test]
fn wp625_a_text_moves_where_its_name_has_another_pin() {
    let setup = "namespace legacy { enum class E { ea = 4 }; constexpr int k() { return 4; } }";
    for (form, text, setup_moved) in [
        (
            "enum",
            "using enum legacy::/*c*/E;",
            "namespace acme { } namespace legacy { enum class E { ea = 4 }; } \
             namespace acme { constexpr int k() { return 4; } }",
        ),
        (
            "assert",
            "static_assert(legacy::/*c*/k() == 4);",
            "namespace acme { enum class E { ea = 4 }; } \
             namespace legacy { constexpr int k() { return 4; } } namespace acme { }",
        ),
    ] {
        let block = format!(
            "namespace legacy {{ int one() {{ return 1; }} {text} int two() {{ return 3; }} }}"
        );
        let moved = block.replacen("legacy", "acme", 1);
        for standard in ["c++20", "c++23"] {
            let tag = format!("text-target-{form}-{standard}");
            let ran = text_run(&tag, (ORDINARY, standard), HELD, (setup, &block, ONE_TWO));
            let main = "int main() { return acme::one() + acme::two(); }";
            ran.publishes(&tag, &[setup_moved, &moved, UNRELATED_MOVED, main, OTHER_MOVED]);
        }
    }
}

/// Limit, as before WP-625: with ladders the whole file of the refused name stays, and
/// the declaration is in no kept list. The image is right and `not_verified`.
#[test]
fn wp625_limit_the_text_of_a_held_file_is_not_kept_in_ladders() {
    for (form, setup, block, result, _) in [FORMS[1], FORMS[5]] {
        for standard in ["c++20", "c++23"] {
            let tag = format!("text-ladders-{form}-{standard}");
            let ran = text_run(&tag, (LADDERS, standard), HELD, (setup, block, result));
            assert_eq!(ran.added(), [OTHER_MOVED], "{tag}");
            let names = if form == "enum-between" {
                vec!["legacy::ea", "legacy::E"]
            } else {
                vec!["legacy::(unnamed)"]
            };
            assert_eq!(stale(&ran.report), names, "{tag}");
        }
    }
}

/// Two translation units read the header that writes the texts.
#[test]
fn wp625_a_header_keeps_the_text_of_a_refused_name_for_every_reader() {
    let header = format!(
        "#pragma once\n#include \"dep/dep.h\"\n{Q}\n{APART}namespace legacy {{ \
         using enum Q<DEPK()>::E; static_assert(DEPK() == 4); inline int one() {{ return 1; }} }}\n"
    );
    for standard in ["c++20", "c++23"] {
        let tag = format!("text-header-{standard}");
        let files = [
            ("dep/dep.h", HELD),
            ("h.h", header.as_str()),
            ("a.cpp", "#include \"h.h\"\nint b();\nint main() { return legacy::one() + b(); }\n"),
            ("b.cpp", "#include \"h.h\"\nint b() { return legacy::one() + 2; }\n"),
        ];
        let ran = ran(&tag, (ORDINARY, standard), &files, "", 4);
        ran.publishes(
            &tag,
            &[
                "int main() { return acme::one() + b(); }",
                "int b() { return acme::one() + 2; }",
                Q_MOVED,
                "namespace acme { } namespace legacy { using enum ::acme::Q<DEPK()>::E; \
                 static_assert(DEPK() == 4); } namespace acme { inline int one() { return 1; } }",
            ],
        );
    }
}

/// `using enum E;` and `using E::a;` in one block declare the name `a` twice, in either
/// order. The name's unit is the using-declaration: it is what a policy keeps and what a
/// refused name pins, and the `using enum` goes with its block. Free, both move, as
/// before WP-625.
#[test]
fn wp625_a_using_enum_beside_a_using_declaration_of_its_enumerator() {
    let e = "namespace legacy { enum class E { a = 4 }; }";
    let e_moved = "namespace acme { enum class E { a = 4 }; }";
    for (order, block) in
        [("enum-first", "using enum E; using E::a;"), ("name-first", "using E::a; using enum E;")]
    {
        let source = format!(
            "{e}\n{APART}namespace legacy {{ {block} }}\n{APART}\
             namespace legacy {{ int u() {{ return static_cast<int>(a); }} }}\n\
             int main() {{ return legacy::u(); }}\n"
        );
        let stays = block.replace("E;", "::acme::E;").replace("E::a", "::acme::E::a");
        let stays = format!("namespace legacy {{ {stays} }}");
        for (mode, options, standard) in [
            ("ordinary-20", ORDINARY, "c++20"),
            ("ordinary-23", ORDINARY, "c++23"),
            ("ladders-20", LADDERS, "c++20"),
            ("ladders-23", LADDERS, "c++23"),
        ] {
            let run = (options, standard);
            let tag = format!("both-names-{order}-{mode}");
            let free = ran(&tag, run, &[("a.cpp", &source)], "", 4);
            let moved = format!("namespace acme {{ {block} }}");
            let user = "namespace acme { int u() { return static_cast<int>(a); } }";
            free.publishes(&tag, &[e_moved, &moved, user, "int main() { return acme::u(); }"]);
            let tag = format!("{tag}-held");
            let held = ran(&tag, run, &[("a.cpp", &source)], "stay legacy::a\n", 4);
            wp343_verified(&tag, &held.report, &held.patch);
            assert_eq!(held.added()[..2], [e_moved, stays.as_str()], "{tag}");
        }
    }
}

/// A frozen file that finds an enumerator through an owned header's `using enum` holds
/// that text: the declaration alone in its block, beside a function, beside a
/// using-declaration of the enumerator, and written by a read-only header too.
#[test]
fn wp625_a_frozen_file_holds_the_using_enum_it_reads_a_name_through() {
    let both = format!("{THIRD}namespace legacy {{ using enum third::E; }}\n");
    for (form, dep, block) in [
        ("alone", THIRD, "using enum third::E;"),
        ("beside", THIRD, "using enum third::E; inline int m() { return 1; }"),
        ("two", THIRD, "using enum third::E; using third::E::a;"),
        ("read-only-too", both.as_str(), "using enum third::E;"),
    ] {
        let header =
            format!("#pragma once\n#include \"dep/dep.h\"\nnamespace legacy {{ {block} }}\n");
        let main = frozen_reader("#include \"own.h\"\n", "static_cast<int>(a)");
        let other = format!("#include \"own.h\"\n{OTHER}");
        for standard in ["c++20", "c++23"] {
            let tag = format!("frozen-enumerator-{form}-{standard}");
            let files = [
                ("dep/dep.h", dep),
                ("own.h", header.as_str()),
                ("m.cpp", &main),
                ("b.cpp", &other),
            ];
            let ran = ran(&tag, (ORDINARY, standard), &files, "", 7);
            assert_eq!(ran.frozen(), 1, "{tag}: {:?}", ran.summary);
            ran.publishes(&tag, &[OTHER_MOVED]);
        }
    }
}

/// Limit, as before WP-625: a `using enum` of an unnamed namespace whose block is in
/// another file is in no list, since its unit id is scoped by a file that is not the
/// block's. Neither its own refused name nor a frozen reader of `ea` holds it. The run
/// goes to its end (a hold would stop it, `unit_unknown`), and nothing is published.
#[test]
fn wp625_limit_the_text_of_an_included_file_in_an_unnamed_namespace_is_no_unit() {
    let block = "namespace legacy { namespace { int one() { return 1; }\n#include \"in.inc\"\n} \
                 int two() { return one() + 3; } }";
    for (form, setup, included, result) in [
        ("refused", OUT_Q, "using enum q::Q<DEPK()>::E;\n", "legacy::two()"),
        (
            "frozen",
            "namespace q { enum class E { ea = 0 }; }",
            "using enum q::E;\n",
            "legacy::two() + static_cast<int>(legacy::/*c*/ea)",
        ),
    ] {
        let main = source(setup, block, result);
        let files =
            [("dep/dep.h", HELD), ("a.cpp", main.as_str()), ("in.inc", included), ("b.cpp", OTHER)];
        for standard in ["c++20", "c++23"] {
            let tag = format!("text-included-{form}-{standard}");
            let ran = ran(&tag, (ORDINARY, standard), &files, "", 4);
            assert_eq!(ran.patch, "", "{tag}");
            assert_eq!(get_str(&ran.summary, "stop_reason"), Some("verify_rejected"), "{tag}");
        }
    }
}

/// Limit: a `using enum` stays (its text has the refused name), and another one of the
/// enumeration, or a `using` of its enumerator, moves. The declarations differ, the
/// introduced name is the same unit, and a unit has one side in the declared rule. The
/// image is right and `not_verified`. It was not published before WP-625.
#[test]
fn wp625_limit_a_name_introduced_on_both_sides_is_reported() {
    let block = "namespace legacy { using enum Q<DEPK()>::E; }";
    for (form, moves) in [("enum", "using enum Q<4>::E;"), ("name", "using Q<4>::E::ea;")] {
        let setup = format!("{Q}\n{APART}namespace legacy {{ {moves} }}");
        let moved = format!("namespace acme {{ {moves} }}");
        for standard in ["c++20", "c++23"] {
            let tag = format!("text-both-sides-{form}-{standard}");
            let ran = text_run(&tag, (ORDINARY, standard), HELD, (&setup, block, "4"));
            let lines = [
                Q_MOVED,
                &moved,
                "namespace legacy { using enum ::acme::Q<DEPK()>::E; }",
                UNRELATED_MOVED,
                OTHER_MOVED,
            ];
            assert_eq!(ran.added(), lines, "{tag}");
            assert_eq!(get_str(&ran.report, "verdict"), Some("not_verified"), "{tag}");
            assert_eq!(stale(&ran.report), ["legacy::ea"], "{tag}");
        }
    }
}

/// [`reported_in`] with `wrong` in the place of `right` in `a.cpp`.
fn reported(tag: &str, ran: &Ran, right: &str, wrong: &str) -> Vec<String> {
    reported_in(tag, ran, &[("a.cpp", right, wrong)])
}

/// What verify reports of the run's image with each `(file, right, wrong)` of `edits`,
/// `wrong` in the place of `right`: `kind name` of each finding group, `stale name` of
/// each stale row and `state` of an observer that is not compared.
pub(super) fn reported_in(tag: &str, ran: &Ran, edits: &[(&str, &str, &str)]) -> Vec<String> {
    let mut texts = Vec::new();
    for (file, right, wrong) in edits {
        let file = ran.root.join("image").join(file);
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(text.matches(right).count(), 1, "{tag}: {text}");
        fs::write(&file, text.replace(right, wrong)).unwrap();
        texts.push((file, text));
    }
    let report = verify_image(&ran.root, tag);
    for (file, text) in texts.into_iter().rev() {
        fs::write(file, text).unwrap();
    }
    assert_ne!(get_str(&report, "verdict"), Some("verified"), "{tag}");
    let groups = get_field(&report, "findings").and_then(|f| get_field(f, "groups"));
    let groups = groups.and_then(Value::as_array).into_iter().flatten();
    let of = |g: &Value, field| get_str(g, field).unwrap_or("").to_owned();
    let mut rows: Vec<String> =
        groups.map(|g| format!("{} {}", of(g, "kind"), of(g, "name"))).collect();
    rows.extend(stale(&report).iter().map(|name| format!("stale {name}")));
    let observers = get_field(&report, "observers").and_then(Value::as_object).unwrap();
    let counts = observers.iter().filter(|(_, n)| n.as_u64().is_some_and(|n| n > 0));
    let compared = ["plan", "selected", "verified", "mismatch", "stale"];
    rows.extend(counts.map(|(s, _)| s.clone()).filter(|s| !compared.contains(&s.as_str())));
    rows
}

/// Wrong images under the rule of a right run. The text that stays goes to `acme`,
/// where the refused name `B` finds another class, whose value is the same or another;
/// it stays with another meaning; or a text that the rule moves stays. Each is refused
/// by a row of its own.
#[test]
fn wp625_a_text_on_the_wrong_side_is_refused() {
    let destination = |k: i32| {
        format!(
            "{HELD}namespace acme {{ struct B {{ static constexpr int k() {{ return {k}; }} }}; }}\n"
        )
    };
    let (assert, using) = (FORMS[1], FORMS[5]);
    for (tag, k, (_, setup, block, result, lines), moved, changed) in [
        (
            "assert-same",
            4,
            assert,
            &["removed legacy::<static_assert>", "added acme::<static_assert>"][..],
            Some((
                "DEPK() == 4",
                "DEPK() != 5",
                &[
                    "removed legacy::<static_assert>",
                    "added legacy::<static_assert>",
                    "stale legacy::(unnamed)",
                ][..],
            )),
        ),
        ("assert-other", 5, assert, &["not_parsed"], None),
        (
            "enum-same",
            4,
            using,
            &[
                "removed legacy::<using_enum legacy::Q<4>::E>",
                "added acme::<using_enum acme::Q<4>::E>",
                "stale acme::ea",
            ],
            Some((
                "Q<DEPK()>",
                "Q<5>",
                &[
                    "removed legacy::<shadow legacy::Q<4>::E::ea>",
                    "removed legacy::<using_enum legacy::Q<4>::E>",
                    "added legacy::<shadow acme::Q<5>::E::ea>",
                    "added legacy::<using_enum acme::Q<5>::E>",
                    "stale legacy::E",
                    "stale legacy::ea",
                ],
            )),
        ),
        (
            "enum-other",
            5,
            using,
            &[
                "removed legacy::<shadow legacy::Q<4>::E::ea>",
                "removed legacy::<using_enum legacy::Q<4>::E>",
                "added acme::<shadow acme::Q<5>::E::ea>",
                "added acme::<using_enum acme::Q<5>::E>",
            ],
            None,
        ),
    ] {
        let dep = destination(k);
        let ran =
            text_run(&format!("wrong-{tag}"), (ORDINARY, "c++20"), &dep, (setup, block, result));
        wp343_verified(tag, &ran.report, &ran.patch);
        let found = reported(tag, &ran, lines[1], &block.replace("legacy", "acme"));
        assert_eq!(found, moved, "{tag}: moved");
        if let Some((right, wrong, rows)) = changed {
            assert_eq!(reported(tag, &ran, right, wrong), rows, "{tag}: changed");
        }
    }
    for (tag, declaration, rows) in [
        ("enum-moves", "using enum Q<4>::E;", &["stale legacy::ea", "stale legacy::E"][..]),
        ("assert-moves", "static_assert(sizeof(int) == 4);", &["stale legacy::(unnamed)"]),
    ] {
        let block =
            |text: &str| format!("int one() {{ return 1; }}{text}int two() {{ return 3; }}");
        let source = format!("namespace legacy {{ {} }}", block(&format!(" {declaration} ")));
        let ran =
            text_run(&format!("wrong-{tag}"), (ORDINARY, "c++20"), HELD, (Q, &source, ONE_TWO));
        wp343_verified(tag, &ran.report, &ran.patch);
        let stays = declaration.replace("Q<", "::acme::Q<");
        let stays = format!(" }} namespace legacy {{ {stays} }} namespace acme {{ ");
        let found = reported(tag, &ran, &block(&format!(" {declaration} ")), &block(&stays));
        assert_eq!(found, rows, "{tag}");
    }
}
