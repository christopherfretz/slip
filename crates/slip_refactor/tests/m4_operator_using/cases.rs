//! WP-5230 consumer, macro viability M-4. Check the rendered image with both
//! readers and exercise the same expansion join used by the migration loop.

use super::*;

const BITMASK_OPERATORS: &str = "namespace legacy::detail {
    enum class E { One = 1 };
    constexpr E operator~(E value) { return value; }
    constexpr E operator|(E left, E) { return left; }
}
";

#[test]
fn m4_operator_using_moves_every_body_landing() {
    let src = format!(
        "{BITMASK_OPERATORS}\
         #define ENABLE() using ::legacy::detail::operator~; using ::legacy::detail::operator |;\n\
         namespace legacy::first {{\n\
             ENABLE()\n\
             int one() {{ return static_cast<int>(operator~(detail::E::One)); }}\n\
         }}\n\
         namespace legacy::second {{ ENABLE() }}\n\
         int main() {{ return legacy::first::one() - 1; }}
"
    );
    let done = converge("m4-operator-using-body", &[("m.cpp", &src)], &one("m.cpp"), "");
    assert_t1_verified("m4 operator body", &done, &["m.cpp"]);
    let image = engine_text(&done, "m.cpp");
    assert!(
        image.contains(
            "#define ENABLE() using ::acme::detail::operator~; using ::acme::detail::operator |;"
        ),
        "{image}"
    );
}

#[test]
fn m4_operator_using_keeps_body_with_one_staying_target() {
    let src = format!(
        "{BITMASK_OPERATORS}\
         #define ENABLE() using legacy::detail::operator~;\n\
         namespace legacy::first {{ ENABLE() }}\n\
         namespace stays {{\n\
             namespace legacy::detail {{\n\
                 enum class E {{ Two = 2 }};\n\
                 constexpr E operator~(E value) {{ return value; }}\n\
             }}\n\
             ENABLE()\n\
         }}\n\
         int main() {{ return static_cast<int>(stays::operator~(stays::legacy::detail::E::Two)) - 2; }}\n"
    );
    let done = converge("m4-operator-using-mixed", &[("m.cpp", &src)], &one("m.cpp"), "");
    let e = engine(&done);
    let image = engine_text(&done, "m.cpp");
    assert!(!e.accepted, "{image}");
    assert_eq!(image, src);
    let [(refusal, subject)] = e.refusals.iter().zip(&e.refusal_subjects).collect::<Vec<_>>()[..]
    else {
        panic!("expected one body refusal: {:?}", e.refusals);
    };
    assert!(refusal.starts_with("macro_body "), "{refusal}");
    assert!(subject.contains("legacy::detail::operator~"), "{subject}");
}

#[test]
fn m4_identifier_using_keeps_body_with_one_staying_target() {
    let src = "namespace legacy::detail {
    constexpr bool any(int value) { return value != 0; }
}
#define ENABLE() using legacy::detail::any;
namespace legacy::first { ENABLE() }
namespace stays {
    namespace legacy::detail {
        constexpr bool any(int value) { return value == 0; }
    }
    ENABLE()
    static_assert(any(0));
}
";
    let done = converge("m4-identifier-using-mixed", &[("m.cpp", src)], &one("m.cpp"), "");
    let e = engine(&done);
    let image = engine_text(&done, "m.cpp");
    assert!(!e.accepted, "{image}");
    assert_eq!(image, src);
    let [(refusal, subject)] = e.refusals.iter().zip(&e.refusal_subjects).collect::<Vec<_>>()[..]
    else {
        panic!("expected one body refusal: {:?}", e.refusals);
    };
    assert!(refusal.starts_with("macro_body "), "{refusal}");
    // The body cannot be respelled for one expansion alone, so keeping the
    // using-declaration where it is would not cure it: the refusal names the
    // target it found (spec/migrate.md §11.4 A-applied, §11.9 (1)), as the
    // operator case above does.
    assert_eq!(subject, "legacy::detail::any(int)");
    assert_eq!(e.pins, ["legacy::detail::any(int)"]);
    // That pin is a cure: with the target staying, the body is right in both
    // expansions and the namespace around the declaration moves.
    let cured = converge(
        "m4-identifier-using-mixed-cured",
        &[("m.cpp", src)],
        &one("m.cpp"),
        "stay legacy::detail::any(int)\n",
    );
    let e = engine(&cured);
    let image = engine_text(&cured, "m.cpp");
    assert!(e.accepted && e.clang_ok, "{:?}\n{image}", e.refusals);
    assert!(image.contains("namespace acme::first { ENABLE() }"), "{image}");
    assert!(image.contains("#define ENABLE() using legacy::detail::any;"), "{image}");
}

#[test]
fn m4_operator_using_keeps_plain_terminal_bytes() {
    let src = format!(
        "{BITMASK_OPERATORS}\
         namespace api {{ using ::legacy::detail::operator |; }}\n\
         int main() {{ return api::operator|(legacy::detail::E::One, legacy::detail::E::One) ==\n\
             legacy::detail::E::One ? 0 : 1; }}\n"
    );
    let done = converge("m4-operator-using-file", &[("m.cpp", &src)], &one("m.cpp"), "");
    assert_t1_verified("m4 plain operator", &done, &["m.cpp"]);
    let image = engine_text(&done, "m.cpp");
    assert!(image.contains("namespace api { using ::acme::detail::operator |; }"), "{image}");
}

#[test]
fn m4_operator_using_requires_every_observer() {
    let header = format!(
        "#pragma once\n{BITMASK_OPERATORS}\
         #define ENABLE() using legacy::detail::operator~;\n"
    );
    let moving = "\
#include \"operators.h\"\n
namespace legacy::first { ENABLE() }\n";
    let staying = "\
#include \"operators.h\"\n
namespace stays {
    namespace legacy::detail {
        enum class E { Two = 2 };
        constexpr E operator~(E value) { return value; }
    }
    ENABLE()
}\n";
    let files =
        [("operators.h", header.as_str()), ("moving.cpp", moving), ("staying.cpp", staying)];
    let observers = [("moving.cpp", &[][..]), ("staying.cpp", &[][..])];
    let done = converge("m4-operator-using-observers", &files, &observers, "");
    let e = engine(&done);
    assert!(!e.accepted, "{}", t1_images(&done));
    assert_eq!(engine_text(&done, "operators.h"), header);
    assert!(e.refusals.iter().any(|r| r.starts_with("contested ")), "{:?}", e.refusals);
}

#[test]
fn m4_operator_using_stringized_second_landing_refuses_macro_body() {
    let src = format!(
        "{BITMASK_OPERATORS}\
         #define STR(x) #x\n\
         #define XSTR(x) STR(x)\n\
         #define ENABLE() using ::legacy::detail::operator~;\n\
         namespace legacy::first {{ ENABLE() }}\n\
         const char *text = XSTR(ENABLE());\n"
    );
    let done = converge("m4-operator-using-stringized", &[("m.cpp", &src)], &one("m.cpp"), "");
    let e = engine(&done);
    let image = engine_text(&done, "m.cpp");
    assert!(!e.accepted, "{image}");
    assert_eq!(image, src);
    assert!(
        e.refusals.iter().any(|r| r.starts_with("macro_body ")),
        "expected macro_body refusal from stringized second landing: {:?}",
        e.refusals
    );
}
