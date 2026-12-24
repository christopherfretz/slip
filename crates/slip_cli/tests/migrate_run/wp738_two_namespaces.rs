//! WP-738. Two namespaces declare one C function, with the default arguments 5
//! and 7, and a function that moves calls it through each of them: the program
//! returns 57. Before the declared name was kept, most of the programs whose
//! declarations are all owned had no image. Each program is migrated as C++23
//! in each mode. What is published returns 57 with Clang, with GCC 13 and with
//! GCC 14; the tables say where nothing is.
use super::wp571_split::migrate_expecting;
use super::wp622_c_linkage::{MODES, gccs};

const STANDARD: &str = "-std=c++23";

/// Where the definition is: at file scope, in the first namespace, in the
/// second one, or in the first without its own `extern "C"`.
const DEFINITIONS: [&str; 4] = ["root", "one", "two", "body"];

/// Where the function that moves calls: by the namespace's name, or after a
/// using-directive in a block for the first and by name for the second.
const CALLS: [&str; 2] = ["name", "directive"];

fn within(namespace: &str, text: &str) -> String {
    if namespace.is_empty() { text.into() } else { format!("namespace {namespace} {{ {text} }}") }
}

/// Migrates the programs of the namespaces `one` and `two` (empty: the global
/// one). `ends` has a row for each definition: the modes that publish
/// (judged control, ladders, ordinary; `-` for none) where `two`'s declaration
/// is owned, a column for each call, and the same where it is read-only.
fn check(one: &str, two: &str, ends: [[&str; 4]; 4]) {
    let declared = |namespace, value: i32| {
        within(namespace, &format!("extern \"C\" int c(int = {value});")) + "\n"
    };
    let called = |namespace: &str| {
        if namespace.is_empty() { "::c()".to_owned() } else { format!("::{namespace}::c()") }
    };
    for (definition, ends) in DEFINITIONS.into_iter().zip(ends) {
        let defined = match definition {
            "root" => "extern \"C\" int c(int a) { return a; }".to_owned(),
            "one" => within(one, "extern \"C\" int c(int a) { return a; }"),
            "two" => within(two, "extern \"C\" int c(int a) { return a; }"),
            _ => within(one, "int c(int a) { return a; }"),
        };
        let variants = [true, false].into_iter().flat_map(|owned| CALLS.map(|call| (owned, call)));
        for ((owned, call), ends) in variants.zip(ends) {
            let second = declared(two, 7);
            let (dep, own) = if owned { ("", second.as_str()) } else { (second.as_str(), "") };
            let dep = format!("#pragma once\n{dep}");
            let own = format!(
                "#pragma once\n#include \"dep/d.h\"\n{}{own}namespace legacy {{ int o(); }}\n",
                declared(one, 5)
            );
            let body = if call == "name" {
                format!("return {} * 10 + {};", called(one), called(two))
            } else {
                format!(
                    "int r; {{ using namespace {one}; r = c() * 10; }} return r + {};",
                    called(two)
                )
            };
            let b = format!(
                "#include \"own.h\"\n{defined}\nnamespace legacy {{ int o() {{ {body} }} }}\n"
            );
            let files = [("dep/d.h", &*dep), ("own.h", &*own), ("b.cpp", &*b)];
            let main = "#include \"own.h\"\nint main() { return legacy::o(); }\n";
            // Images that GCC has judged: two modes often publish the same one.
            let mut judged = Vec::new();
            for ((mode, options), end) in MODES.into_iter().zip(ends.chars()) {
                let place = if owned { "own" } else { "dep" };
                let tag = format!("wp738-two-{one}-{two}-{place}-{definition}-{call}-{mode}");
                let tag = tag.replace("::", "_");
                let run = migrate_expecting(&[STANDARD], &tag, main, &files, "", (options, 0));
                assert_eq!(run.code, 57, "{tag}: {:?}", run.summary);
                let published = !run.patch.is_empty();
                assert_eq!(published, end == 'P', "{tag}: {} {}", run.stop(), run.patch);
                if !published || judged.contains(&run.patch) {
                    continue;
                }
                assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
                for codes in gccs(&run, &tag, STANDARD, &["m.cpp", "b.cpp"], 2) {
                    assert_eq!(codes, [Some(57); 2], "{tag}: {}", run.patch);
                }
                judged.push(run.patch);
            }
        }
    }
}

/// The second namespace does not move.
#[test]
fn wp738_defaults_of_the_old_namespace_and_another() {
    let ends = [
        ["PPP", "PP-", "PPP", "PP-"],
        ["PPP", "PPP", "PPP", "--P"],
        ["PPP", "PP-", "PPP", "PP-"],
        ["PPP", "PPP", "PPP", "--P"],
    ];
    check("legacy", "other", ends);
}

/// Both move, as members of the old namespace.
#[test]
fn wp738_defaults_of_two_nested_namespaces() {
    let ends = [
        ["PPP", "PP-", "PPP", "PP-"],
        ["PPP", "PPP", "PPP", "PP-"],
        ["PPP", "PPP", "PPP", "PP-"],
        ["PPP", "PPP", "PPP", "PP-"],
    ];
    check("legacy::a", "legacy::b", ends);
}

/// Both move, and one is in the other.
#[test]
fn wp738_defaults_of_the_old_namespace_and_a_nested_one() {
    let ends = [
        ["PPP", "PP-", "PPP", "PP-"],
        ["PPP", "PPP", "PPP", "PP-"],
        ["PPP", "PPP", "PPP", "PP-"],
        ["PPP", "PPP", "PPP", "PP-"],
    ];
    check("legacy", "legacy::b", ends);
}

/// The destination declares it: a move would join the two declarations, which
/// give the parameter two defaults. Nothing is published but where the
/// function stays with a read-only declaration.
#[test]
fn wp738_defaults_of_the_old_namespace_and_the_new_one() {
    let ends = [
        ["---", "---", "PPP", "PP-"],
        ["---", "---", "---", "---"],
        ["---", "---", "PPP", "PP-"],
        ["---", "---", "---", "---"],
    ];
    check("legacy", "acme", ends);
}

/// The second declaration is at file scope.
#[test]
fn wp738_defaults_of_the_old_namespace_and_the_global_one() {
    let ends = [
        ["PPP", "PP-", "PPP", "PP-"],
        ["PPP", "PPP", "PPP", "--P"],
        ["PPP", "PP-", "PPP", "PP-"],
        ["PPP", "PPP", "PPP", "--P"],
    ];
    check("legacy", "", ends);
}
