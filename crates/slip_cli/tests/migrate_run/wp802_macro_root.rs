//! WP-802: a macro opens the namespace that moves, and the unit already has code in the
//! destination. Since Kiln WP-6068 the split of such a root is certified, so
//! `migrate run` writes the image, and what the destination declares can change a call.
//!
//! C++20 and C++23, the judged engine and the site ladders. The values are those of GCC
//! 13, GCC 14 and Clang 19.
use super::one_pass::by_digest;
use super::wp630_flipped_value::hand_image;
use super::wp630_kiln_pin::{ENGINE, LADDERS};
use super::wp630_known_base::{both_gcc, migrated_with};
use super::*;

const OPEN: &str = "#define OPEN namespace legacy {\nOPEN\n";
const STANDARDS: [&str; 2] = ["c++20", "c++23"];

/// The destination has a function that nothing in the root calls. The root moves, and
/// the image returns 1 as before.
#[test]
fn wp802_a_root_of_a_macro_moves_into_a_populated_destination() {
    let _judge = by_digest();
    let gcc = both_gcc();
    let source = format!(
        "namespace acme {{ int dep() {{ return 5; }} }}\n{OPEN}\
         int moves() {{ return 1; }}\n}}\nint main() {{ return legacy::moves(); }}\n"
    );
    for standard in STANDARDS {
        for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
            let tag = format!("macro-root-right-{mode}-{standard}");
            let (patch, report, summary, values) =
                migrated_with(&gcc, &tag, standard, options, &source, "");
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            wp343_verified(&tag, &report, &patch);
            assert!(patch.contains("return acme::moves()"), "{tag}: {patch}");
            assert_eq!(values, [vec![1; gcc.len() + 1], vec![1; gcc.len() + 1]], "{tag}");
        }
    }
}

/// Wrong twins: a call in the root, or an unqualified call that depends on a type of the
/// root, finds the function of the destination once the root is there. The program
/// returns 7, and the image written by hand returns 5, with every compiler. `slip verify`
/// refuses that image and nothing is published. The callee of the first is in the argument
/// of a macro: for a plain `h` the engine writes `::h`, which is right (WP-964).
#[test]
fn wp802_a_function_of_the_destination_that_a_moved_root_finds_is_not_published() {
    let _back_out = back_out::back_out();
    let gcc = both_gcc();
    let row = |value| vec![value; gcc.len() + 1];
    for (name, before, body, after) in [
        (
            "overload",
            "#define NAME(X) X\nnamespace acme { int h(int) { return 5; } }\nint h(long) { return 7; }\n",
            "int moves() { return NAME(h)(1); }\n",
            "int main() { return legacy::moves(); }\n",
        ),
        (
            "template",
            "namespace acme { template <class T> int h(T) { return 5; } }\n\
             template <class T> int h(const T *) { return 7; }\n",
            "template <class T> int moves(T t) { return h(&t); }\n",
            "int main() { return legacy::moves(1); }\n",
        ),
        (
            "argument-dependent",
            "namespace acme { template <class T> int pick(const T &) { return 5; } struct S {}; }\n\
             int pick(...) { return 7; }\n",
            "struct Tok { int k; };\n",
            "template <class T> int go(const T &t) { return pick(t); }\n\
             int main() { return go(legacy::Tok{1}); }\n",
        ),
    ] {
        let source = format!("{before}{OPEN}{body}}}\n{after}");
        for standard in STANDARDS {
            if name == "overload" {
                let tag = format!("macro-root-{name}-path-{standard}");
                let plain = source.replace("NAME(h)", "h");
                let (patch, _, summary, values) =
                    migrated_with(&gcc, &tag, standard, ENGINE, &plain, "");
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
                assert!(patch.contains("return ::h(1);"), "{tag}: {patch}");
                assert_eq!(values, [row(7), row(7)], "{tag}");
            }
            for (mode, options) in [("engine", ENGINE), ("ladders", LADDERS)] {
                let tag = format!("macro-root-{name}-{mode}-{standard}");
                let (patch, _, summary, values) =
                    migrated_with(&gcc, &tag, standard, options, &source, "");
                assert_eq!(patch, "", "{tag}: published");
                let stop = get_str(&summary, "stop_reason");
                assert_eq!(stop, Some("base_verified"), "{tag}");
                assert_eq!(values[0], row(7), "{tag}");
            }
            let tag = format!("macro-root-{name}-{standard}");
            let (verdict, findings, values) = hand_image(&gcc, &tag, standard, &source, "");
            assert_eq!(values, row(5), "{tag}: the edit changes the value");
            assert_eq!(verdict, "not_verified", "{tag}: {findings:?}");
        }
    }
}
