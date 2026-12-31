//! Review probes for WP-1055: the name is written in the macro's body, or comes whole
//! through an argument. Each test says what the package asks for.
use super::super::emitted_images::clang;
use super::wp982::{Run, items, published};
use super::*;

const CALLS: &str = "#pragma once
namespace acme { struct There {}; }
#define CALL(x) ::legacy::pick(x)\n";
const ONE: &str = "#include \"c.h\"
namespace legacy { inline int pick(int) { return 0; } }
int other();
int main() { return CALL(1) + other(); }\n";
const OTHER: &str = "#include \"c.h\"
namespace legacy { inline int pick(long) { return 2; } }
int other() { return CALL(1L) - 2; }\n";
const BOTH: &str = "namespace acme { struct There {}; }
namespace legacy {
inline int pick(int) { return 1; }
inline int pick(long) { return 2; }
}
#define CALL(x) ::legacy::pick(x)
int main() { return CALL(1) + CALL(1L) - 3; }\n";

fn run(tag: &str, main: &str, policy: &'static str, more: &[(&'static str, &str)]) -> Ended {
    let tag = format!("zz-wp1055-{tag}");
    Run { tag: &tag, dep: "", main, policy, more }.by(&clang(), "c++17", &ONLY)
}

fn is_published(ended: &Ended) {
    published(ended, &clang(), "c++17", [0, 0]);
}

fn is_listed(ended: &Ended) {
    let list = items(ended);
    assert!(list.contains(&["spelling", "place_read_two_ways"]), "{list:?}: {}", ended.out);
}

#[test]
fn zz_two_overloads_of_a_name_in_the_body_are_one_edit() {
    is_published(&run("body", BOTH, "", &[]));
}

#[test]
fn zz_two_units_of_a_name_in_the_body_are_one_edit() {
    is_published(&run("units", ONE, "", &[("c.h", CALLS), ("b.cpp", OTHER)]));
}

#[test]
fn zz_two_overloads_of_a_whole_name_in_an_argument_are_one_edit() {
    let main = "namespace acme { struct There {}; }
namespace legacy { namespace m {
inline int pick(int) { return 1; }
inline int pick(long) { return 2; }
} }
#define TWO(name) static_cast<int (*)(int)>(name)(1) + static_cast<int (*)(long)>(name)(1L)
int main() { return TWO(::legacy::m::pick) - 3; }\n";
    is_published(&run("argument", main, "", &[]));
}

#[test]
fn zz_a_name_in_the_body_with_one_that_stays_is_a_list_item() {
    is_listed(&run("body-stays", BOTH, "stay legacy::pick(long)\n", &[]));
}

#[test]
fn zz_two_units_of_a_name_in_the_body_with_one_that_stays_are_a_list_item() {
    let more = [("c.h", CALLS), ("b.cpp", OTHER)];
    is_listed(&run("units-stays", ONE, "stay legacy::pick(long)\n", &more));
}
