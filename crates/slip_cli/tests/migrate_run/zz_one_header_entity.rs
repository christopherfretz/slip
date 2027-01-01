//! Probes: one entity of one header that two units spell differently (WP-1092).
use super::conflict_list::{items, readers};
use super::plan_gaps::run;
use super::*;

const GLOBAL: &str = "namespace legacy { struct T { int x; }; }\n\
    static int glob_len(legacy::T) { return (int)sizeof(__PRETTY_FUNCTION__); }\n";

fn list(name: &str, files: &[(&str, &str)]) -> (Value, String) {
    let ran = run(name, "c++17", "", files, &[]);
    let list = ran.list();
    (list, fs::read_to_string(ran.root.join("rounds/conflicts.txt")).unwrap())
}

#[test]
fn zz_one_header_entity_spelled_twice_is_one_item() {
    let header = format!("#pragma once\n{GLOBAL}");
    let (list, text) = list(
        "zz-spelled",
        &[
            ("m.cpp", "int main() {}\n"),
            ("h.h", &header),
            ("a.cpp", "#include \"h.h\"\nint a() { return glob_len({}); }\n"),
            ("b.cpp", "#include \"./h.h\"\nint b() { return glob_len({}); }\n"),
        ],
    );
    let [item] = items(&list) else { panic!("{text}") };
    assert_eq!(get_u64(readers(item), "count"), Some(2), "{text}");
}

#[test]
fn zz_also_differs_names_a_header_entity_once() {
    let header = "#pragma once\nnamespace legacy { inline int shared_len() { \
                  return (int)sizeof(__PRETTY_FUNCTION__); } }\n";
    let global = format!("#pragma once\n{GLOBAL}");
    let unit = |name: &str, dot: &str| {
        format!(
            "#include \"{dot}h.h\"\n#include \"{dot}g.h\"\n\
             int {name}() {{ return legacy::shared_len() + glob_len({{}}); }}\n"
        )
    };
    let (a, b) = (unit("a", ""), unit("b", "./"));
    let (list, text) = list(
        "zz-twice",
        &[("m.cpp", "int main() {}\n"), ("h.h", header), ("g.h", &global), ("a.cpp", &a), ("b.cpp", &b)],
    );
    let named = text.lines().filter(|l| l.trim().starts_with("also differs: function glob_len")).count();
    assert_eq!((items(&list).len(), named), (1, 1), "{text}");
}
