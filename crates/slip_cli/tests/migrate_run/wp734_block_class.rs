//! WP-734 (`docs/wp/WP-734.md`): a class that a block declares by an elaborated type
//! specifier, `struct E *p`, where a class of the destination has its name.
use super::wp630_kiln_pin::{ENGINE, LADDERS};
use super::wp630_known_base::{both_gcc, migrated_with};
use super::*;

/// Where the block names the class first. Each body ends in `pick` of a pointer to it.
const FORMS: [(&str, &str); 10] = [
    ("declaration", "struct E *p = nullptr; return pick(p);"),
    ("two-declarators", "struct E *p = nullptr, *q = p; return pick(q);"),
    ("if", "if (struct E *p = nullptr) return 9; else return pick(p);"),
    ("while", "while (struct E *p = nullptr) return 9; return pick((struct E *)nullptr);"),
    ("for", "for (struct E *p = nullptr; !p;) return pick(p); return 9;"),
    ("cast", "return pick((struct E *)nullptr);"),
    ("sizeof", "int n = sizeof(struct E *); E *p = nullptr; return n ? pick(p) : 9;"),
    (
        "handler",
        "try { throw 1; } catch (struct E **p) { return pick(*p); } \
         catch (int) { return pick((struct E *)nullptr); }",
    ),
    ("lambda", "auto l = [](struct E *p) { return pick(p); }; return l(nullptr);"),
    ("local-class", "struct L { struct E *p; } l{}; return pick(l.p);"),
];

/// Each mode with the end of its run. The loss shows only in the ordinary mode, so that one
/// runs at C++17, C++20 and C++23. The two that publish nothing run at C++23 alone.
const MODES: [(&str, &[&str], &str); 3] = [
    ("ordinary", &[], "refusal_free"),
    ("ladders", LADDERS, "reader_not_accepted"),
    ("engine", ENGINE, "base_verified"),
];

/// KNOWN WRONG in the ordinary mode, not a wanted result: `E` is a class of the block, and
/// `pick` of it is the template, 5. The destination has an `E`, so in the image `struct E`
/// names that one, and `pick` is the other overload, 3. The ordinary mode publishes it. The
/// engine and the site ladders publish nothing.
///
/// `handler` is right: the judge refuses the image that moves the function, which then
/// stays, and the rest is published.
///
/// Where the destination has no `E` the image is right, 5, and only the ordinary mode
/// publishes it. In the other two that is a lost move: the function has no digest while
/// such a class has no place in it (WP-652 is to give it one).
///
/// The same at Kiln `69eb598d4` and at `3c6aabacd`.
#[test]
fn wp734_known_wrong_a_class_of_a_block_becomes_the_destinations_5_to_3_in_the_ordinary_mode_only()
{
    // GCC 13 if the host has it, else GCC 14, and Clang.
    let gcc = &both_gcc()[..1];
    let row = |value| [value; 2];
    let taken =
        ("namespace acme { struct E { char c[3]; }; }\n", "int pick(acme::E *) { return 3; }");
    let free = ("namespace acme { struct F { char c[3]; }; }\n", "");
    let programs =
        FORMS.map(|(form, body)| (form, body, taken, if form == "handler" { 5 } else { 3 }));
    let harmless = ("free", FORMS[0].1, free, 5);
    for (form, body, (dependency, overload), after) in programs.into_iter().chain([harmless]) {
        let source = format!(
            "#include \"dep/dep.h\"\nnamespace legacy {{\n\
             template <class T> int pick(T *) {{ return 5; }}\n{overload}\n\
             int f() {{ {body} }}\n}}\nint main() {{ return legacy::f(); }}\n"
        );
        for standard in ["c++17", "c++20", "c++23"] {
            for (mode, options, stop) in MODES {
                if mode != "ordinary" && standard != "c++23" {
                    continue;
                }
                // With no other function that could move, this one ends another way.
                let handled = form == "handler" && mode == "ladders";
                let stop = if handled { "base_verified" } else { stop };
                let tag = format!("block-class-{form}-{mode}-{standard}");
                let (patch, _, summary, values) =
                    migrated_with(gcc, &tag, standard, options, &source, dependency);
                assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{tag}");
                if mode == "ordinary" {
                    assert!(patch.contains("+namespace acme {"), "{tag}: {patch}");
                    assert_eq!(values, [row(5), row(after)], "{tag}");
                    // Refused where it moves, so it stays: a second round, with it as the pin.
                    let refused = form == "handler";
                    let ended = (get_u64(&summary, "rounds_run"), get_u64(&summary, "pins_added"));
                    let expected = if refused { (Some(2), Some(1)) } else { (Some(1), Some(0)) };
                    assert_eq!(ended, expected, "{tag}");
                    let stays = patch.contains("namespace legacy { int f() {");
                    assert_eq!(stays, refused, "{tag}: {patch}");
                } else {
                    assert_eq!(patch, "", "{tag}");
                    // The ladders leave an image, which is the program as it was.
                    assert!(values.iter().all(|value| *value == row(5)), "{tag}: {values:?}");
                }
            }
        }
    }
}
