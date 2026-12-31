//! WP-1065, `spec/landed/edits/WP-1065.md` §5: an enumeration of the moved namespace has
//! the name of a namespace that the destination holds. `slip rename --kind enum` is the
//! step for it, and the `rename` line with the word `enum` checks it.
use super::super::conflict_list::{at, what};
use super::*;

/// The destination's namespace of that name, in a file that the run does not edit.
fn there(name: &str) -> String {
    format!("#pragma once\nnamespace acme {{\nnamespace {name} {{ int x; }}\n}}\n")
}

/// One reader has both, the other the enumeration alone. The program returns 6.
fn colliding<'a>(
    root: &'a Path,
    standard: &'a str,
    name: &str,
    (head, first, second): (&str, &str, &str),
) -> Program<'a> {
    let header = format!(
        "#pragma once\nnamespace legacy {{\n{head} {name} {{ {first}, {second} }};\n\
         inline int weight({name} c) {{\n  switch (c) {{\n  case {name}::{first}: return 1;\n  \
         case {name}::{second}: return 5;\n  }}\n  return 9;\n}}\n}}\n"
    );
    let main = format!(
        "#include \"dep/x.h\"\n#include \"conv.h\"\nint other();\n\
         int main() {{\n  legacy::{name} c = legacy::{name}::{second};\n  \
         return legacy::weight(c) + other() + acme::{name}::x;\n}}\n"
    );
    let other = format!(
        "#include \"conv.h\"\nint other() {{ return legacy::weight(legacy::{name}::{first}); }}\n"
    );
    let mut program = differing(root, standard);
    program.names = ["legacy", "acme"];
    program.main = main;
    program.files = vec![("dep/x.h", there(name)), ("conv.h", header), ("other.cpp", other)];
    program
}

const UNSCOPED: (&str, &str, &str) = ("enum", "A", "B");
const SCOPED: (&str, &str, &str) = ("enum class", "One", "Two");

/// Without the step nothing is published, and the list has the conflict at the
/// enumeration. With it the run publishes, the digest accepts each reader, and both
/// trees are one program.
#[test]
fn wp1065_the_step_for_an_enumeration_beside_a_namespace() {
    for (tag, name, new, of) in
        [("unscoped", "Conv", "Conv_old", UNSCOPED), ("scoped", "Scope", "Scope_old", SCOPED)]
    {
        for standard in STANDARDS {
            let root = test_root(&format!("wp1065-{tag}-{standard}"));
            let mut program = colliding(&root, standard, name, of);
            let items = program.refused("");
            let kinds = ["collision/declaration", "sema_redefinition_different_kind"];
            let item = items.iter().find(|item| what(item)[2] == "conflict");
            let item = item.unwrap_or_else(|| panic!("{items:?}"));
            assert_eq!(what(item)[..2], kinds, "{items:?}");
            let column = of.0.len() as u64 + 2;
            assert_eq!(at(item), ("conv.h", 3, column), "{item:?}");

            let step = format!("rename legacy::{name} {new} enum\n");
            let command = program.renames(&step, &format!("`legacy::{name}`"));
            let said = format!(" --from legacy::{name} --to {new} --kind enum ");
            assert!(command.contains(&said), "{command}");
            assert!(program.files[1].1.contains(&format!("{} {new} {{", of.0)), "{command}");
            assert_eq!(program.files[0].1, there(name));

            program.checked(&step);
            let (_, summary) = program.published(&step);
            assert_eq!(get_u64(&summary, "not_decided"), Some(0), "{summary:?}");
            assert_eq!(get_u64(&summary, "decided_by_digest"), Some(2), "{summary:?}");
            assert_eq!(program.values(), [6, 6]);
        }
    }
}

/// The kind is in the command when the line has none, for `slip rename` takes no
/// enumeration without it. Another kind means another entity.
#[test]
fn wp1065_an_enumeration_is_renamed_and_checked() {
    let main = "namespace old { enum x { A = 3 }; struct S { enum class y { B }; }; }\n\
                int main() { return old::x::A + int(old::S::y::B); }\n";
    for (tag, step) in [("kind", "rename old::x z enum\n"), ("none", "rename old::x z\n")] {
        let root = test_root(&format!("wp1065-line-{tag}"));
        let mut program = renaming(&root, "c++17", main);
        let why = "is not applied: there is no `old::z`; nothing is called `old::x`";
        program.without_command("rename old::x z class\n", why);
        let command = program.renames(step, "`old::x`");
        assert!(command.contains(" --from old::x --to z --kind enum "), "{command}");
        assert_eq!(program.main, main.replace("enum x", "enum z").replace("::x", "::z"));
        program.checked(step);
        // One in a class: a line without a kind can be about a data member.
        let why = "a line that ends with `class`, `function`, `variable` or `enum` is checked";
        program.without_command("rename old::S::y w\n", why);
        let member = "rename old::S::y w enum\n";
        program.renames(member, "`old::S::y`");
        program.checked(member);
        assert_eq!(program.values(), [3, 3]);
    }
}
