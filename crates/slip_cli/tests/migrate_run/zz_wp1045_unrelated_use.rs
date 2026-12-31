//! Review probe (WP-1045): a use that does not go through the directive is refused. The list
//! must name the use alone; no item may claim that a form of the directive is wrong for it.
use super::conflict_list::{at, items};
use super::one_pass::ONE_PASS;
use super::wp438_judge::run_to_end;
use super::*;

#[track_caller]
fn only_the_use(tag: &str, later: &str) {
    with_directive(tag, "", later, "");
}

/// `earlier` stands before the directive; `more` names a second namespace `other` in both headers.
#[track_caller]
fn with_directive(tag: &str, earlier: &str, later: &str, more: &str) {
    let (mine, theirs) = match more {
        "" => (String::new(), String::new()),
        name => (
            format!("namespace legacy::proj::{name} {{ inline int g(int) {{ return 1; }} }}\n"),
            format!("namespace legacy::proj::{name} {{ inline int g(long) {{ return 6; }} }}\n"),
        ),
    };
    let inst = format!("#pragma once\nnamespace legacy::proj::inst {{ inline int f(int) {{ return 1; }} }}\n{mine}");
    let part = format!("#pragma once\nnamespace legacy::proj::inst {{ inline int f(long) {{ return 6; }} }}\n{theirs}");
    let u = format!(
        "#pragma once\n#include \"inst.h\"\nnamespace legacy::proj::unit {{\n{earlier}using namespace inst;\n\
         inline int h1() {{ return f(1); }}\n{later}}}\n"
    );
    let b = "#include \"dep/part.h\"\n#include \"u.h\"\nint b() { return legacy::proj::unit::h(); }\n";
    let main = "#include \"u.h\"\nint b();\nint main() { return legacy::proj::unit::h() + b() > 0 ? 0 : 1; }\n";
    let files = [("inst.h", &*inst), ("dep/part.h", &*part), ("u.h", &*u), ("b.cpp", b)];
    let root = test_root(&format!("zz-wp1045-{tag}"));
    let rounds = root.join("rounds");
    let options = [ONE_PASS, &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let (code, said, _) =
        run_to_end(&root, "40", main, "", &files, (&options, "c++23"), |_| ());
    assert_eq!(code, 1, "{said}");
    let list = json::parse(&fs::read(rounds.join("conflicts.json")).unwrap()).unwrap();
    let places: Vec<_> = items(&list).iter().map(|item| (at(item).0, at(item).1)).collect();
    let line = u.lines().position(|line| line == "using namespace inst;").unwrap() as u64 + 1;
    assert!(!places.contains(&("u.h", line)), "{tag}: an item at the directive: {list:?}");
}

/// In the directive's own block, written through the nested namespace.
#[test]
fn zz_wp1045_a_qualified_use_in_the_block_is_no_item_of_the_directive() {
    only_the_use("same", "inline int k() { return inst::f(5L); }\ninline int h() { return h1() + k() - 1; }\n");
}

/// After the directive's block has closed.
#[test]
fn zz_wp1045_a_use_behind_the_block_is_no_item_of_the_directive() {
    only_the_use(
        "behind",
        "}\nnamespace legacy::proj::other {\ninline int k() { return inst::f(5L); }\n}\n\
         namespace legacy::proj::unit {\ninline int h() { return h1() + legacy::proj::other::k() - 1; }\n",
    );
}

/// Before the directive.
#[test]
fn zz_wp1045_a_use_before_the_directive_is_no_item_of_it() {
    with_directive(
        "before",
        "inline int k() { return inst::f(5L); }\n",
        "inline int h() { return h1() + k() - 1; }\n",
        "",
    );
}

/// An entity of a namespace that the directive does not name.
#[test]
fn zz_wp1045_a_use_of_another_namespace_is_no_item_of_the_directive() {
    with_directive(
        "other",
        "",
        "inline int k() { return other::g(5L); }\ninline int h() { return h1() + k() - 1; }\n",
        "other",
    );
}
