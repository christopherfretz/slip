//! WP-652 (`docs/wp/WP-652.md`): a class that the noexcept-specifier of a member function
//! first declares is that function's own, not one of the block around a local class; and the
//! limits of the places where a class can be declared.
use super::refused::{TEXTS, refused_for};
use super::wp652_placed_class::{CXX, MODES, MOVES, Run, migrated, publishes, publishes_by_code};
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

/// The class goes into the stream of the function that the front end names as its context.
/// Where it stood in the list of the function AROUND the local class, that function had no
/// digest, and the ordinary mode published the image that returns 3.
///
/// Without the digest of this unit the engine and the site ladders publish nothing for any of
/// these, and the ordinary mode never the value 3.
///
/// Now verify refuses the image that moves the function, it stays, and the other image is
/// verified. In the ordinary mode nothing is left to publish for the two.
#[test]
fn wp652_a_class_of_a_member_s_noexcept_specifier_does_not_become_the_destinations() {
    let _back_out = back_out::back_out();
    for &(form, functions) in MEMBERS {
        let source = taken(functions);
        for (mode, options) in MODES {
            for standard in CXX {
                if standard != "c++23" && form != "plain" {
                    continue;
                }
                let tag = format!("signature-{form}-{mode}-{standard}");
                let files = [("a.cpp", source.as_str()), ("dep/dep.h", DESTINATION)];
                let run = migrated(&tag, standard, options, &files);
                if mode == "ordinary" && matches!(form, "method" | "class-of-the-namespace") {
                    publishes_nothing(&tag, &run, "base_verified", 5);
                } else {
                    publishes(&tag, &run, [5, 5]);
                }
            }
        }
    }
}

/// The harmless form, in code that no move touches, beside the movers in one file. Without the
/// digest of this unit the engine and the site ladders publish nothing, and the ordinary mode an
/// image that is not verified. Now all three publish.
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
        for (mode, options) in MODES {
            for standard in CXX {
                if standard != "c++23" && mode != "engine" {
                    continue;
                }
                let tag = format!("signature-elsewhere-{form}-{mode}-{standard}");
                let files = [("a.cpp", source.as_str())];
                publishes(&tag, &migrated(&tag, standard, options, &files), [4, 4]);
            }
        }
    }
}

/// LIMIT: a friend declaration in a local class declares the class of the block first, and no
/// list has it. The function stays indeterminate, also where the class is named again behind
/// it. By the records alone the engine and the site ladders publish nothing. The comparison finds
/// the same code, and then both publish. The ordinary mode keeps the function,
/// since what the two images recorded differs, and publishes 5, not verified.
#[test]
fn wp652_limit_a_class_that_a_friend_declares_first() {
    let _back_out = back_out::back_out();
    for (form, class) in [
        ("member", "struct L { friend struct E; int k = 1; };"),
        ("alone", "struct L { friend struct E; };"),
    ] {
        let source =
            taken(&format!("int f() {{ {class} struct E *p = nullptr; return pick(p); }}"));
        for (mode, options) in MODES {
            for standard in CXX {
                let tag = format!("friend-{form}-{mode}-{standard}");
                let files = [("a.cpp", source.as_str()), ("dep/dep.h", DESTINATION)];
                if mode != "ordinary" {
                    let tag = format!("{tag}-compared");
                    publishes_by_code(&tag, &migrated(&tag, standard, options, &files), [5, 5]);
                }
                let records: &[&str] = if mode == "ordinary" { &[] } else { &["--records-only"] };
                let run = migrated(&tag, standard, &[options, records].concat(), &files);
                match mode {
                    "engine" => publishes_nothing(&tag, &run, "base_verified", 5),
                    "ladders" => publishes_nothing(&tag, &run, "reader_not_accepted", 5),
                    _ => {
                        assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"));
                        assert!(run.patch.contains("+} namespace legacy { int f()"), "{tag}");
                        assert_eq!(get_str(&run.report, "verdict"), Some("not_verified"), "{tag}");
                        // One value for each compiler that the host has.
                        let row = vec![5; run.values[0].len()];
                        assert_eq!(run.values, [row.clone(), row], "{tag}");
                    }
                }
            }
        }
    }
}

/// LIMIT, with no class of a block in it: a lambda in the initializer of an enumerator has no
/// digest, so the enumerator is indeterminate. The destination's `pick` is the better match for
/// the call in it. No mode publishes the enumerator, and only the site ladders with the comparison
/// publish the rest.
#[test]
fn wp652_limit_a_lambda_in_an_enumerator_s_initializer() {
    let _back_out = back_out::back_out();
    let dependency = "namespace acme { constexpr int pick(int) { return 3; } }\n";
    let source = "#include \"dep/dep.h\"\nconstexpr int pick(long) { return 5; }\n\
                  namespace legacy { enum { A = [] { return pick(0); }() }; int f() { return A; } }\n\
                  int main() { return legacy::f(); }\n";
    for (mode, options) in MODES {
        for standard in ["c++20", "c++23"] {
            let tag = format!("enumerator-{mode}-{standard}");
            let files = [("a.cpp", source), ("dep/dep.h", dependency)];
            let (stop, records): (_, &[&str]) = match mode {
                "engine" => ("base_verified", &[]),
                "ladders" => {
                    // With the comparison `A` alone stays: `f` moves, and names it by its path.
                    let tag = format!("{tag}-compared");
                    let run = migrated(&tag, standard, options, &files);
                    publishes_by_code(&tag, &run, [5, 5]);
                    assert!(run.patch.contains("return ::legacy::A;"), "{tag}: {}", run.patch);
                    ("reader_not_accepted", &["--records-only"])
                }
                _ => ("verify_rejected", &[]),
            };
            let options = [options, records].concat();
            publishes_nothing(&tag, &migrated(&tag, standard, &options, &files), stop, 5);
        }
    }
}

/// KNOWN LIMIT, not a wanted result: "Name-derived strings passed on" (`spec/verify.md` §8), and
/// `typeid(T).name()`, which is not compared ("Open questions" there). The move
/// changes the text of `__PRETTY_FUNCTION__` and of `typeid(...).name()`, and a program that
/// reads it returns another value. The control has no class of a block and always ended like
/// this in all three modes. With such a class beside it the function had no digest, which hid
/// the limit from the engine and the site ladders: they published nothing. These two compare the
/// compiled programs and refuse the changed text of `__PRETTY_FUNCTION__` (WP-713), so the run
/// releases the reader; the image with `typeid` they publish.
#[test]
fn wp652_limit_text_derived_from_a_name_beside_a_class_of_a_block() {
    let refused = refused_for(TEXTS);
    let class = "struct Q *p = nullptr; if (p) return 99; ";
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
            for (mode, options) in MODES {
                for standard in CXX {
                    if standard != "c++20" && mode != "engine" {
                        continue;
                    }
                    let tag = format!("name-{form}-{beside}-{mode}-{standard}");
                    let run = migrated(&tag, standard, options, &[("a.cpp", &source)]);
                    publishes(&tag, &run, values);
                }
            }
        }
    }
    refused.runs(8);
}
