//! Friends of a dependency for which the run published the other file before
//! the friend took a path, and publishes nothing now.
use super::dependency_friends::{MODES, OTHER_IMAGE, STANDARDS, migrate};

fn lost(cases: &[(&str, &str, &str)]) -> Vec<String> {
    let mut lost = vec![];
    for (tag, dep, main) in cases {
        let main = format!("#include \"dep/dep.h\"\n{main}");
        for standard in STANDARDS {
            for options in MODES {
                let run = migrate(standard, tag, dep, &main, &[], options);
                if !run.patch.contains(OTHER_IMAGE) {
                    lost.push(format!("{tag} {standard} {options:?}: {}", run.stop()));
                }
            }
        }
    }
    lost
}

/// The dependency declares the function at block scope and then in the
/// namespace, so a path names it. Without the friend everything moves.
#[test]
fn zz_a_block_scope_declaration_before_the_one_in_the_namespace_does_not_end_the_run() {
    let dep = "namespace legacy { inline int call() { int g(); return g(); } int g(); }\n";
    let main = "namespace legacy { class A { friend int g(); int v = 7; }; }
int legacy::g() { return 7; }
int main() { return sizeof(legacy::A) ? legacy::call() : 0; }
";
    let lost = lost(&[("block-then-namespace", dep, main)]);
    assert!(lost.is_empty(), "{lost:#?}");
}

/// `friend R ::legacy::g();` names `R::legacy`, so the rooted form cannot help a
/// function that returns a class by value.
#[test]
fn zz_a_friend_that_returns_a_class_behind_a_nearer_name_does_not_end_the_run() {
    let result = "namespace legacy { struct R { int v; }; R g(); }\n";
    let near = format!(
        "{result}namespace acme {{ namespace legacy {{ inline ::legacy::R g() {{ return {{9}}; }} }} }}\n"
    );
    let main = "namespace legacy { class A { friend R g(); int v = 7; }; }
::legacy::R legacy::g() { return {7}; }
int main() { return sizeof(legacy::A) ? ::legacy::g().v : 0; }
";
    let member = main.replace("friend", "struct legacy { }; friend");
    let cases = [("result-near", &*near, main), ("result-member", result, &*member)];
    let lost = lost(&cases);
    assert!(lost.is_empty(), "{lost:#?}");
}
