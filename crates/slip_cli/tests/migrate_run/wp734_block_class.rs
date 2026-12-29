//! WP-734 (`docs/wp/WP-734.md`): a class that a block declares by an elaborated type
//! specifier, `struct E *p`, where a class of the destination has its name.
use super::wp630_kiln_pin::{ENGINE, LADDERS};
use super::wp630_known_base::{both_gcc, migrated_with};
use super::wp652_placed_class::refused_rows;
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

/// `E` is a class of the block, and `pick` of it is the template, 5. The destination has an
/// `E` too, so where `f` moves, `struct E` names that one, and `pick` is the other overload, 3.
/// The ordinary mode published that image until the function had a digest (WP-652). Now verify
/// refuses it, `f` stays, and each mode publishes an image that returns 5. The site ladders
/// publish nothing for `handler`.
///
/// Where the destination has no `E`, all three modes publish, 5.
#[test]
fn wp734_a_class_of_a_block_does_not_become_the_destinations() {
    let _back_out = back_out::back_out();
    // GCC 13 if the host has it, else GCC 14, and Clang.
    let gcc = &both_gcc()[..1];
    let five = vec![5; 2];
    let taken =
        ("namespace acme { struct E { char c[3]; }; }\n", "int pick(acme::E *) { return 3; }");
    let free = ("namespace acme { struct F { char c[3]; }; }\n", "");
    let programs = FORMS.map(|(form, body)| (form, body, taken));
    for (form, body, (dependency, overload)) in
        programs.into_iter().chain([("free", FORMS[0].1, free)])
    {
        let source = format!(
            "#include \"dep/dep.h\"\nnamespace legacy {{\n\
             template <class T> int pick(T *) {{ return 5; }}\n{overload}\n\
             int f() {{ {body} }}\n}}\nint main() {{ return legacy::f(); }}\n"
        );
        // The statement that holds the class.
        let node = match form {
            "if" => "IfStmt",
            "while" => "WhileStmt",
            "cast" => "ReturnStmt",
            "handler" => "CXXCatchStmt",
            _ => "DeclStmt",
        };
        for (mode, options) in [("ordinary", &[][..]), ("ladders", LADDERS), ("engine", ENGINE)] {
            let stop = match (form, mode) {
                ("handler", "ladders") => "base_verified",
                _ => "refusal_free",
            };
            for standard in ["c++17", "c++20", "c++23"] {
                // The site ladders end alike at the three; one run is enough.
                if mode == "ladders" && standard != "c++23" {
                    continue;
                }
                let tag = format!("block-class-{form}-{mode}-{standard}");
                let (patch, report, summary, values) =
                    migrated_with(gcc, &tag, standard, options, &source, dependency);
                assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{tag}");
                // A mode that publishes nothing can leave an image, the program as it was.
                assert!(values.iter().all(|value| *value == five), "{tag}: {values:?}");
                // Refused where it moves, so it stays: another round, with it as a pin.
                let ended = (get_u64(&summary, "rounds_run"), get_u64(&summary, "pins_added"));
                let (rounds, pins) = match (form, mode) {
                    ("free", _) => (1, 0),
                    ("handler", "ladders") => (1, 3),
                    (_, "ordinary") => (2, 1),
                    (_, "ladders") => (1, 2),
                    _ => (1, 1),
                };
                assert_eq!(ended, (Some(rounds), Some(pins)), "{tag}");
                let stays = patch.contains("namespace legacy { int f() {");
                assert_eq!(stays, form != "free" && stop == "refusal_free", "{tag}: {patch}");
                if stop == "refusal_free" {
                    assert!(patch.contains("+namespace acme {"), "{tag}: {patch}");
                    wp343_verified(&tag, &report, &patch);
                    assert_eq!(values.len(), 2, "{tag}");
                } else {
                    assert_eq!(patch, "", "{tag}");
                }
                if mode == "engine" && form != "free" {
                    assert_eq!(refused_rows(&summary), [["Changed", node, ""]], "{tag}");
                }
            }
        }
    }
}
