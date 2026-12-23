//! WP-630 (`docs/wp/WP-630.md`, "A known base behind a dependent object"): what the
//! next Kiln pin has to bring back.
use super::wp630_kiln_pin::{ENGINE, run};
use super::*;

/// The judged engine moves a name `legacy::In::Base` after `.` or `->` when the class
/// is a known base of the object, although the object's type is dependent. `this` in a
/// class template with a dependent base beside it, and an object of a local class of a
/// template, are the two carriers.
///
/// Each program moves as a whole, `slip verify` says `verified`, and the image returns
/// 4 as before, with Clang and GCC. That is the answer of Kiln `93c1f65b6`.
///
/// At `301d44dbb` this test FAILS, and it is not to be changed or ignored for that.
/// Since Kiln's WP-5523 such a name has no lookup route, so nothing proposes a new
/// spelling for it. It keeps `legacy::`, does not build after the move, and the engine
/// rejects the image (`use of undeclared identifier 'legacy'`) and publishes nothing.
/// The pin does not land before a front end that brings these programs back.
#[test]
fn wp630_a_known_base_behind_a_dependent_object_moves_in_the_engine() {
    let nested = "namespace legacy { namespace In { struct Base { int m() { return 4; } }; } }\n";
    let inline = nested.replace("namespace In", "inline namespace In");
    let direct = "namespace legacy { struct Base { int m() { return 4; } }; }\n";
    let every = &["c++17", "c++20", "c++23"][..];
    let mut ends = Vec::new();
    for (name, declared, base, standards) in [
        ("direct", direct.to_owned(), "legacy::Base", every),
        ("nested", nested.to_owned(), "legacy::In::Base", &["c++23"]),
        (
            "alias",
            format!("{nested}namespace legacy {{ namespace NA = In; }}\n"),
            "legacy::In::Base",
            &["c++23"],
        ),
        (
            "directive",
            format!("{nested}namespace legacy {{ using namespace In; }}\n"),
            "legacy::In::Base",
            &["c++23"],
        ),
        ("inline", inline, "legacy::In::Base", &["c++23"]),
    ] {
        for (carrier, class, result) in [
            (
                "this",
                format!(
                    "template <class T> struct A {{}};\n\
                     template <class T> struct C : A<T>, {base} {{\n\
                     int g() {{ return this->{base}::m(); }}\n}};"
                ),
                "C<int>{}.g()",
            ),
            (
                "local",
                format!(
                    "template <class T> int g(T) {{\n\
                     struct L : {base} {{}} l;\nreturn l.{base}::m();\n}}"
                ),
                "g(1)",
            ),
        ] {
            let source = format!("{declared}{class}\nint main() {{ return {result}; }}\n");
            for standard in standards {
                let tag = format!("known-base-{carrier}-{name}-{standard}");
                let (patch, report, summary) = run(&tag, standard, ENGINE, &source, "");
                let stop = get_str(&summary, "stop_reason").unwrap().to_owned();
                if stop == "refusal_free" {
                    wp343_verified(&tag, &report, &patch);
                    for line in source.lines().filter(|line| line.contains("legacy")) {
                        let moved = format!("+{}", line.replace("legacy", "acme"));
                        assert!(patch.contains(&moved), "{tag}: `{moved}`:\n{patch}");
                    }
                }
                ends.push((tag, stop));
            }
        }
    }
    assert_eq!(ends.len(), 14);
    ends.retain(|(_, stop)| stop != "refusal_free");
    assert!(ends.is_empty(), "nothing is published for {ends:#?}");
}
