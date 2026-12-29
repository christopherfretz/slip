//! Review probes for WP-951. The union and policy tests fail at the reviewed
//! commit. The other three pass, and each is the one test that fails when a
//! clause of `Names::read` is taken out (hidden friends; the kind of a name;
//! the namespaces in the path of a root entity).
use super::conflict_list::{PICK, items, judged};
use super::wp463_ladders::rows;
use super::*;

const MAIN: &str = "#include \"dep/neu.h\"\nnamespace old { inline int pick(unsigned char) { return 2; } }\n\
                    int main() { char c = 0; return old::pick(c) - 2; }\n";

fn line(list: &Value) -> String {
    let [item] = items(list) else { panic!("{list:?}") };
    get_str(&rows(item, "resolutions")[0], "line").unwrap().to_owned()
}

/// A member of an unnamed union is a name of the namespace around it.
#[test]
fn zz_a_proposed_name_skips_a_member_of_an_unnamed_union() {
    let root = test_root("zz-union");
    let there =
        format!("{PICK}namespace neu {{ static union {{ int pick_old; float other_; }}; }}\n");
    let (list, _) = judged(&root, MAIN, &[("dep/neu.h", &there)], ("c++17", "1"));
    assert_ne!(line(&list), "rename old::pick pick_old function");
}

/// The policy file reads each line that steps.next holds.
#[test]
fn zz_the_policy_reads_the_next_file_after_a_collision() {
    let root = test_root("zz-next");
    judged(&root, MAIN, &[("dep/neu.h", PICK)], ("c++17", "1"));
    let next = std::fs::read_to_string(root.join("rounds/steps.next")).unwrap();
    assert!(slip_model::migrate::Policy::parse(&next).is_ok(), "{next}");
}

/// A hidden friend of a file that is only read is one of the name's functions:
/// `slip rename` refuses the name, so none is printed.
#[test]
fn zz_no_rename_beside_a_read_only_hidden_friend() {
    let root = test_root("zz-friend");
    let main = MAIN.replace("namespace old", "#include \"dep/old.h\"\nnamespace old");
    let friend = "#pragma once\nnamespace old { struct R { friend int pick(R) { return 0; } }; }\n";
    let files = [("dep/neu.h", PICK), ("dep/old.h", friend)];
    let (list, _) = judged(&root, &main, &files, ("c++17", "1"));
    assert!(line(&list).starts_with("stay "), "{list:?}");
}

/// A namespace that only a file that is only read opens, with a member, takes
/// its name.
#[test]
fn zz_a_namespace_of_a_read_only_file_takes_its_name() {
    let root = test_root("zz-ns");
    let main = MAIN.replace("namespace old", "#include \"dep/old.h\"\nnamespace old");
    let ns = "#pragma once\nnamespace old { namespace pick_old { struct Q {}; } }\n";
    let files = [("dep/neu.h", PICK), ("dep/old.h", ns)];
    let (list, _) = judged(&root, &main, &files, ("c++17", "1"));
    assert_eq!(line(&list), "rename old::pick pick_old_2 function");
}

/// `struct count;` in a file that is only read: `slip rename` refuses to rename
/// the destination's variable of that name, so none is printed.
#[test]
fn zz_no_rename_of_a_variable_whose_name_a_read_only_file_declares() {
    let root = test_root("zz-tag");
    let main = "#include \"dep/g.h\"\n#include \"dep/decl.h\"\n#include \"neu.h\"\n\
                namespace old { struct Rest {}; inline int f() { return count; } }\n\
                int main() { return old::f() - 2; }\n";
    let files = [
        ("dep/g.h", "#pragma once\ninline int count = 2;\n"),
        ("dep/decl.h", "#pragma once\nnamespace neu { struct count; }\n"),
        ("neu.h", "#pragma once\nnamespace neu { inline int count = 1; }\n"),
    ];
    let (list, _) = judged(&root, main, &files, ("c++17", "1"));
    assert!(line(&list).starts_with("stay "), "{list:?}");
}
