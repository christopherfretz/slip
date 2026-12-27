//! WP-630 (`docs/wp/WP-630.md`): a qualifier after `.` or `->` whose first component is
//! declared in a block. Kiln gives the function as the scope of such a route, not a
//! namespace. Slip reads the declaration found and the steps to it, never the scope.
use super::wp630_kiln_pin::{ENGINE, LADDERS, rejected};
use super::wp630_known_base::{both_gcc, migrated_with};
use super::*;

/// `body` as a member function of a class template with a dependent base (`@` is
/// `this->`), and as a function template with an object of a local class (`@` is `l.`).
/// Both have the bases `bases`.
fn programs(namespaces: &str, bases: &str, body: &str) -> [(&'static str, String); 2] {
    let program = |class: String, result| {
        format!("{namespaces}{class}\nint main() {{\nreturn {result};\n}}\n")
    };
    let this = format!(
        "template <class T> struct A {{}};\ntemplate <class T>\nstruct C : A<T>, {bases} {{\n\
         int g() {{\n{}\n}}\n}};",
        body.replace('@', "this->")
    );
    let local = format!(
        "template <class T> int g(T) {{\nstruct L : {bases} {{}} l;\n{}\n}}",
        body.replace('@', "l.")
    );
    [("this", program(this, "C<int>{}.g()")), ("local", program(local, "g(1)"))]
}

const BOTH: &[(&str, &[&str])] = &[("engine", ENGINE), ("ladders", LADDERS)];
const TYPES: &str = "struct B { int m() { return 4; } };\n\
                     template <class> struct TB { int m() { return 4; } };\n";
/// A part of `legacy` that stays, so that an alias of `legacy` still has a target.
const KEPT: &str = "namespace legacy { struct Other { int o; }; }\n";

/// Runs `source` at C++20 and C++23, with each of `modes`. Everything
/// moves, `slip verify` says `verified`, the image has the line `moved`, and `value` is
/// returned before and after, with g++ 13, g++ 14 and clang++ 19.
fn moves(
    name: &str,
    modes: &[(&str, &[&str])],
    source: &str,
    dependency: &str,
    value: i32,
    moved: &str,
) {
    let gcc = both_gcc();
    for standard in ["c++20", "c++23"] {
        for (mode, options) in modes {
            let tag = format!("block-{name}-{mode}-{standard}");
            let (patch, report, summary, values) =
                migrated_with(&gcc, &tag, standard, options, source, dependency);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            wp343_verified(&tag, &report, &patch);
            assert!(patch.contains(&format!("+{moved}\n")), "{tag}: `{moved}`:\n{patch}");
            let row = vec![value; gcc.len() + 1];
            assert_eq!(values, [row.clone(), row], "{tag}");
        }
    }
}

/// A namespace alias in the block. It keeps its target, a part of which stays, and the
/// name behind it is written with the new namespace.
#[test]
fn wp630_a_qualifier_through_a_block_scope_alias_moves() {
    let namespaces = format!("#include \"dep/dep.h\"\nnamespace legacy {{\n{TYPES}}}\n");
    let body = "namespace Z = legacy;\nreturn @Z::B::m();";
    for (carrier, source) in programs(&namespaces, "legacy::B", body) {
        let object = if carrier == "this" { "this->" } else { "l." };
        let moved = format!("return {object}acme::B::m();");
        moves(&format!("alias-{carrier}"), BOTH, &source, KEPT, 4, &moved);
    }
}

/// A using-declaration in the block, of a class, a typedef, a type alias, an alias
/// template and a class template. It moves, and the name found through it stays as
/// written.
#[test]
fn wp630_a_qualifier_through_a_block_scope_using_declaration_moves() {
    let namespaces = format!(
        "namespace legacy {{\n{TYPES}typedef B Def;\nusing Al = B;\n\
         template <class T> using AT = TB<T>;\n}}\n"
    );
    for (name, base, written) in [
        ("B", "legacy::B", "B"),
        ("Def", "legacy::B", "Def"),
        ("Al", "legacy::B", "Al"),
        ("AT", "legacy::TB<int>", "AT<int>"),
        ("TB", "legacy::TB<int>", "TB<int>"),
    ] {
        let body = format!("using legacy::{name};\nreturn @{written}::m();");
        for (carrier, source) in programs(&namespaces, base, &body) {
            let moved = format!("using acme::{name};");
            moves(&format!("using-{name}-{carrier}"), BOTH, &source, "", 4, &moved);
        }
    }
}

/// One function declares a name twice, or hides a namespace. All routes of the function
/// have the same scope, so a key made of it would mix up the two. The first digit comes
/// from `legacy::B` (4), the rest from `other::B` (50), so 4 * 10 + 50. The engine.
#[test]
fn wp630_blocks_of_one_function_keep_their_own_names() {
    let namespaces = format!(
        "#include \"dep/dep.h\"\nnamespace legacy {{\n{TYPES}}}\n\
         namespace other {{ struct B {{ int m() {{ return 50; }} }}; }}\n"
    );
    for (name, body, moved) in [
        (
            "siblings",
            "int a, b;\n{ namespace Z = legacy;\na = @Z::B::m();\n}\n\
             { namespace Z = other;\nb = @Z::B::m();\n}\nreturn a * 10 + b;",
            "a = @acme::B::m();",
        ),
        (
            "inner",
            "int a, b;\nnamespace Z = other;\n{ namespace Z = legacy;\na = @Z::B::m();\n}\n\
             b = @Z::B::m();\nreturn a * 10 + b;",
            "a = @acme::B::m();",
        ),
        (
            "new-name",
            "namespace Z = legacy;\nnamespace acme = other;\nint a = @Z::B::m();\n\
             return a * 10 + @acme::B::m();",
            "int a = @::acme::B::m();",
        ),
    ] {
        for (carrier, source) in programs(&namespaces, "legacy::B, other::B", body) {
            let object = if carrier == "this" { "this->" } else { "l." };
            let moved = moved.replace('@', object);
            moves(&format!("{name}-{carrier}"), &BOTH[..1], &source, KEPT, 90, &moved);
        }
    }
}

/// Without a part of `legacy` that stays, the alias has no target any more. The
/// engine rejects that image and keeps the whole file. That is the limit of WP-576
/// (`wp584_limit_an_alias_of_the_moving_namespace_rejects_the_run`), without a template
/// too, and the same at Kiln `93c1f65b6`.
#[test]
fn wp630_limit_a_block_scope_alias_of_the_moving_namespace_keeps_the_file() {
    let gcc = both_gcc();
    let namespaces = format!("namespace legacy {{\n{TYPES}}}\n");
    let body = "namespace Z = legacy;\nreturn @Z::B::m();";
    let plain = format!(
        "{namespaces}int g() {{\nlegacy::B b;\nnamespace Z = legacy;\nreturn b.Z::B::m();\n}}\n\
         int main() {{\nreturn g();\n}}\n"
    );
    let templates = programs(&namespaces, "legacy::B", body);
    for (carrier, source) in templates.into_iter().chain([("plain", plain)]) {
        for standard in ["c++20", "c++23"] {
            let tag = format!("block-limit-{carrier}-{standard}");
            let (patch, _, summary, values) =
                migrated_with(&gcc, &tag, standard, ENGINE, &source, "");
            let row = ("diagnostic", "expected namespace name");
            assert_eq!(rejected(&tag, &summary, &patch), [row], "{tag}");
            assert_eq!(values[0], vec![4; gcc.len() + 1], "{tag}");
        }
    }
}
