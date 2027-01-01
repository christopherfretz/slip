//! WP-652 (`docs/wp/WP-652.md`): a class that the noexcept-specifier of a member function
//! first declares is that function's own, not one of the block around a local class; and the
//! limits of the places where a class can be declared.
use super::one_pass::by_compiler;
use super::refused::{TEXTS, refused_for};
use super::unplaced_ends::published_right;
use super::wp567_member_qualifier::refused_whole;
use super::wp623_unedited::{NAME_TEXT, accepts_the_text_of};
use super::wp630_kiln_pin::LADDERS;
use super::wp652_placed_class::{
    CXX, JUDGED_MODES, MOVES, Run, migrated, publishes, publishes_by_code,
};
use super::*;

/// The member function whose noexcept-specifier declares the class `E`, by form. `pick` of it is
/// the template, 5, and `h` does not throw; for the destination's `E` they are 3 and it does.
const MEMBERS: &[(&str, &str)] = &[
    (
        "plain",
        "int f() { struct L { void m() noexcept(pick((struct E *)0) == 5) {} }; return noexcept(L().m()) ? 5 : 3; }",
    ),
    (
        "const",
        "int f() { struct L { void m() const noexcept(pick((struct E *)0) == 5) {} }; return noexcept(L().m()) ? 5 : 3; }",
    ),
    (
        "static",
        "int f() { struct L { static void m() noexcept(pick((struct E *)0) == 5) {} }; return noexcept(L::m()) ? 5 : 3; }",
    ),
    (
        "constructor",
        "int f() { struct L { L() noexcept(pick((struct E *)0) == 5) {} }; return noexcept(L()) ? 5 : 3; }",
    ),
    (
        "destructor",
        "int f() { struct L { ~L() noexcept(pick((struct E *)0) == 5) {} }; L *l = nullptr; return noexcept(l->~L()) ? 5 : 3; }",
    ),
    (
        "conversion",
        "int f() { struct L { operator int() noexcept(pick((struct E *)0) == 5) { return 1; } }; return noexcept(L().operator int()) ? 5 : 3; }",
    ),
    (
        "call",
        "int f() { struct L { int operator()() noexcept(pick((struct E *)0) == 5) { return 1; } }; return noexcept(L()()) ? 5 : 3; }",
    ),
    (
        "nested-noexcept",
        "int f() { struct L { void m() noexcept(noexcept(h((struct E *)0))) {} }; return noexcept(L().m()) ? 5 : 3; }",
    ),
    (
        "nested-class",
        "int f() { struct L { struct M { void m() noexcept(pick((struct E *)0) == 5) {} }; }; return noexcept(L::M().m()) ? 5 : 3; }",
    ),
    (
        "lambda",
        "int f() { return [] { struct L { void m() noexcept(pick((struct E *)0) == 5) {} }; return noexcept(L().m()) ? 5 : 3; }(); }",
    ),
    (
        "variable-lambda",
        "inline int v = [] { struct L { void m() noexcept(pick((struct E *)0) == 5) {} }; return noexcept(L().m()) ? 5 : 3; }();\nint f() { return v; }",
    ),
    (
        "method",
        "struct A { int g() { struct L { void m() noexcept(pick((struct E *)0) == 5) {} }; return noexcept(L().m()) ? 5 : 3; } };\nint f() { return A().g(); }",
    ),
    (
        "class-of-the-namespace",
        "struct L { void m() noexcept(pick((struct E *)0) == 5) {} };\nint f() { return noexcept(L().m()) ? 5 : 3; }",
    ),
];

const DESTINATION: &str = "namespace acme { struct E { char c[3]; }; }\n";

/// A program whose destination has a class `E`.
fn taken(functions: &str) -> String {
    format!(
        "#include \"dep/dep.h\"\nnamespace legacy {{\n\
         template <class T> constexpr int pick(T *) {{ return 5; }}\n\
         constexpr int pick(acme::E *) {{ return 3; }}\n\
         template <class T> constexpr int h(T *) noexcept {{ return 5; }}\n\
         constexpr int h(acme::E *) noexcept(false) {{ return 3; }}\n\
         {functions}\n}}\nint main() {{ return legacy::f(); }}\n"
    )
}

/// The run publishes nothing, with `stop`, and an image that it left is the program as it was.
fn publishes_nothing(tag: &str, run: &Run, stop: &str, value: i32) {
    assert_eq!(get_str(&run.summary, "stop_reason"), Some(stop), "{tag}");
    assert_eq!(run.patch, "", "{tag}");
    assert!(run.values.iter().flatten().all(|v| *v == value), "{tag}: {:?}", run.values);
}

/// How a judged mode ends where verify accepts no image.
fn stop_of(mode: &str) -> &'static str {
    if mode == "engine" { "base_verified" } else { "reader_not_accepted" }
}

/// The class goes into the stream of the function that the front end names as its context, and
/// not into the list of the function AROUND the local class, which then had no digest. Without
/// the digest of this unit the engine and the site ladders publish nothing for any of these.
///
/// Now verify refuses the image that moves the function, it stays, and the other image is
/// verified.
#[test]
fn wp652_a_class_of_a_member_s_noexcept_specifier_does_not_become_the_destinations() {
    let _back_out = back_out::back_out();
    for &(form, functions) in MEMBERS {
        let source = taken(functions);
        for (mode, options) in JUDGED_MODES {
            for standard in CXX {
                if standard != "c++23" && form != "plain" {
                    continue;
                }
                let tag = format!("signature-{form}-{mode}-{standard}");
                let files = [("a.cpp", source.as_str()), ("dep/dep.h", DESTINATION)];
                let run = migrated(&tag, standard, options, &files);
                publishes(&tag, &run, [5, 5]);
            }
        }
    }
}

/// The same programs in one pass: it keeps no function back, and refuses the image.
#[test]
fn wp652_the_one_pass_refuses_a_class_of_a_member_s_noexcept_specifier() {
    for &(form, functions) in MEMBERS {
        let source = taken(functions);
        let files = [("a.cpp", source.as_str()), ("dep/dep.h", DESTINATION)];
        let mut expected = vec![
            "Changed a.cpp:7",
            "DerivedChanged a.cpp:7",
            "denotes_other a.cpp:7",
            "digest_different a.cpp:7",
        ];
        if form == "class-of-the-namespace" {
            expected.insert(1, "Changed a.cpp:8");
            *expected.last_mut().unwrap() = "digest_different a.cpp:8";
        }
        if form == "variable-lambda" {
            // The variable and the call operator.
            expected.insert(1, "DerivedChanged a.cpp:7");
        }
        for standard in CXX {
            let tag = format!("wp652-signature-{form}-one-pass-{standard}");
            assert_eq!(refused_whole(&tag, standard, &files, &[], Some(5)), expected, "{tag}");
        }
    }
}

/// The harmless form, in code that no move touches, beside the movers in one file. Without the
/// digest of this unit the one pass and the site ladders publish nothing. Now both publish.
#[test]
fn wp652_a_harmless_class_of_a_noexcept_specifier_elsewhere_does_not_stop_the_run() {
    for (form, functions) in [
        (
            "local",
            "int o() { struct L { void m() noexcept(sizeof(struct Y *) == 8) {} }; return noexcept(L().m()); }",
        ),
        (
            "namespace",
            "struct L { void m() noexcept(sizeof(struct Y *) == 8) {} }; int o() { return noexcept(L().m()); }",
        ),
    ] {
        let source = format!("namespace other {{ {functions} }}\n{MOVES}");
        for (mode, options) in [("one-pass", &ONE_PASS[..]), ("ladders", LADDERS)] {
            for standard in CXX {
                if standard != "c++23" && mode != "one-pass" {
                    continue;
                }
                let tag = format!("signature-elsewhere-{form}-{mode}-{standard}");
                let files = [("a.cpp", source.as_str())];
                publishes(&tag, &migrated(&tag, standard, options, &files), [4, 4]);
            }
        }
    }
}

/// Functions with a local class whose friend declaration is the first of `E`, by form.
fn befriended() -> [(&'static str, String); 2] {
    [
        ("member", "struct L { friend struct E; int k = 1; };"),
        ("alone", "struct L { friend struct E; };"),
    ]
    .map(|(form, class)| {
        (form, taken(&format!("int f() {{ {class} struct E *p = nullptr; return pick(p); }}")))
    })
}

/// LIMIT: a friend declaration in a local class declares the class of the block first, and no
/// list has it. The function stays indeterminate, also where the class is named again behind
/// it. By the records alone the engine and the site ladders publish nothing. The comparison finds
/// the same code, and then both publish.
#[test]
fn wp652_limit_a_class_that_a_friend_declares_first() {
    let _back_out = back_out::back_out();
    for (form, source) in befriended() {
        for (mode, options) in JUDGED_MODES {
            for standard in CXX {
                let tag = format!("friend-{form}-{mode}-{standard}");
                let files = [("a.cpp", source.as_str()), ("dep/dep.h", DESTINATION)];
                let compared = migrated(&format!("{tag}-compared"), standard, options, &files);
                publishes_by_code(&tag, &compared, [5, 5]);
                let options = [options, &["--records-only"]].concat();
                let run = migrated(&tag, standard, &options, &files);
                publishes_nothing(&tag, &run, stop_of(mode), 5);
            }
        }
    }
}

/// The same programs in one pass.
#[test]
fn wp652_limit_the_one_pass_refuses_a_class_that_a_friend_declares_first() {
    let expected = [
        "DerivedIndeterminate a.cpp:3",
        "DerivedIndeterminate a.cpp:3",
        "Indeterminate a.cpp:7",
        "denotes_other a.cpp:7",
        "digest_unknown a.cpp:7",
    ];
    for (form, source) in befriended() {
        let files = [("a.cpp", source.as_str()), ("dep/dep.h", DESTINATION)];
        for standard in CXX {
            let tag = format!("wp652-friend-{form}-one-pass-{standard}");
            assert_eq!(refused_whole(&tag, standard, &files, &[], Some(5)), expected, "{tag}");
        }
    }
}

const ENUMERATOR: [(&str, &str); 2] = [
    (
        "a.cpp",
        "#include \"dep/dep.h\"\nconstexpr int pick(long) { return 5; }\n\
         namespace legacy { enum { A = [] { return pick(0); }() }; int f() { return A; } }\n\
         int main() { return legacy::f(); }\n",
    ),
    ("dep/dep.h", "namespace acme { constexpr int pick(int) { return 3; } }\n"),
];

/// LIMIT, with no class of a block in it: a lambda in the initializer of an enumerator has no
/// digest, so the enumerator is indeterminate. The destination's `pick` is the better match for
/// the call in it. No mode publishes the enumerator, and only the site ladders with the comparison
/// publish the rest.
#[test]
fn wp652_limit_a_lambda_in_an_enumerator_s_initializer() {
    let _back_out = back_out::back_out();
    for (mode, options) in JUDGED_MODES {
        for standard in ["c++20", "c++23"] {
            let tag = format!("enumerator-{mode}-{standard}");
            let mut options = options.to_vec();
            if mode == "ladders" {
                // With the comparison `A` alone stays: `f` moves, and names it by its path.
                let tag = format!("{tag}-compared");
                let run = migrated(&tag, standard, &options, &ENUMERATOR);
                publishes_by_code(&tag, &run, [5, 5]);
                assert!(run.patch.contains("return ::legacy::A;"), "{tag}: {}", run.patch);
                options.push("--records-only");
            }
            let run = migrated(&tag, standard, &options, &ENUMERATOR);
            publishes_nothing(&tag, &run, stop_of(mode), 5);
        }
    }
}

/// The same program in one pass. The digest is equal, and the row of `pick` has no known place
/// (`spec/landed/migrate/WP-1104.md`). The compiled comparison needs the place and refuses.
#[test]
fn wp1104_the_one_pass_publishes_a_lambda_in_an_enumerator_s_initializer() {
    let patch = [
        "-namespace legacy { enum { A = [] { return pick(0); }() }; int f() { return A; } }",
        "-int main() { return legacy::f(); }",
        "+namespace acme { enum { A = [] { return ::pick(0); }() }; int f() { return A; } }",
        "+int main() { return acme::f(); }",
    ];
    for standard in CXX {
        let tag = format!("wp652-enumerator-one-pass-{standard}");
        let root = test_root(&tag);
        wp343_migrate(&root, standard, &ENUMERATOR, &["a.cpp"], &[]);
        published_right((&tag, &root), standard, "a.cpp", &patch, 5);
        let _judge = by_compiler();
        let causes =
            refused_whole(&format!("{tag}-by-compiler"), standard, &ENUMERATOR, &[], Some(5));
        assert_eq!(causes, ["DerivedChanged a.cpp:3", "DerivedChanged dep/dep.h:1"], "{tag}");
    }
}

/// KNOWN LIMIT, not a wanted result: "Name-derived strings passed on" (`spec/verify.md` §8), and
/// `typeid(T).name()`, which is not compared ("Open questions" there). The move
/// changes the text of `__PRETTY_FUNCTION__` and of `typeid(...).name()`, and a program that
/// reads it returns another value. The control has no class of a block and always ended like
/// this in the site ladders. With such a class beside it the function had no digest, which hid
/// the limit from them: they published nothing. They compare the compiled programs and refuse the
/// changed text of `__PRETTY_FUNCTION__` (WP-713), so the run releases the reader; the image with
/// `typeid` they publish. The one pass publishes that one too, and the other only with the line
/// of the steps file that accepts such a text.
#[test]
fn wp652_limit_text_derived_from_a_name_beside_a_class_of_a_block() {
    let refused = refused_for(TEXTS);
    let steps = test_root("wp652-name-text-steps");
    let steps = steps.join("steps");
    fs::write(&steps, NAME_TEXT).unwrap();
    let accepted = [&ONE_PASS[..], &["--steps", steps.to_str().unwrap()]].concat();
    let class = "struct Q *p = nullptr; if (p) return 99; ";
    let mut programs = Vec::new();
    for (form, values) in [("pretty", [108, 97]), ("typeid", [101, 99])] {
        for (beside, class) in [("control", ""), ("class", class)] {
            let source = if form == "pretty" {
                format!(
                    "namespace legacy {{ struct S {{}}; }}\n\
                     int r(legacy::S) {{ {class}const char *s = __PRETTY_FUNCTION__; return s[6]; }}\n\
                     int main() {{ return r({{}}); }}\n"
                )
            } else {
                format!(
                    "#include <typeinfo>\nnamespace legacy {{ struct S {{}}; }}\n\
                     int main() {{ {class}return typeid(legacy::S).name()[3]; }}\n"
                )
            };
            programs.push((form, beside, source.clone(), values));
            let one_pass = if form == "pretty" { &accepted[..] } else { &ONE_PASS };
            for (mode, options) in [("accepted", one_pass), ("ladders", LADDERS)] {
                for standard in CXX {
                    if standard != "c++20" && mode != "accepted" {
                        continue;
                    }
                    let tag = format!("name-{form}-{beside}-{mode}-{standard}");
                    let run = migrated(&tag, standard, options, &[("a.cpp", &source)]);
                    publishes(&tag, &run, values);
                    if (form, mode) == ("pretty", "accepted") {
                        accepts_the_text_of(&run.summary, "r(legacy::S)", "/a.cpp");
                    }
                }
            }
        }
    }
    refused.runs(2);
    for (form, beside, source, values) in &programs {
        for standard in CXX {
            let tag = format!("name-{form}-{beside}-one-pass-{standard}");
            let files = [("a.cpp", source.as_str())];
            if *form == "typeid" {
                publishes(&tag, &migrated(&tag, standard, &ONE_PASS, &files), *values);
            } else {
                let causes = refused_whole(&format!("wp652-{tag}"), standard, &files, &[], None);
                assert_eq!(causes, ["name_text a.cpp:2"], "{tag}");
            }
        }
    }
}
