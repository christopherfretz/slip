//! Review probes of WP-1106: what the nine tests of `unplanned_qualifier.rs` leave open.

use std::collections::BTreeMap;

use slip_model::Shard;

use super::one_pass_lists::one_pass_in;
use super::unplanned_reader::{apply, value_of};
use super::wp438_judge::run_text;
use super::*;

const STD: &str = "c++20";

fn run(name: &str, files: &[(&str, &str)], main: &str) -> (case_scratch::Scratch, (i32, String)) {
    let root = test_root(&format!("zz-probe-{name}"));
    let options = one_pass_in(&root, &[]);
    let options: Vec<_> = options.iter().map(String::as_str).collect();
    let ended = run_text(&root, "20", main, "", files, (&options, STD), |_| {});
    (root, ended)
}

fn movements(root: &Path, ended: &(i32, String)) -> BTreeMap<String, u64> {
    let summary = json::parse(&fs::read(root.join("summary.json")).expect(&ended.1)).unwrap();
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let plan = Digest::from_hex(get_str(&summary, "plan").unwrap()).unwrap();
    let mut all = BTreeMap::new();
    for unit in get_field(&summary, "units").and_then(Value::as_array).unwrap() {
        let reader = Digest::from_hex(get_str(unit, "observer").unwrap()).unwrap();
        let bytes = store.read_shard(&plan, Phase::Map, 1, &reader).unwrap().unwrap();
        for counter in Shard::from_bytes(&bytes).unwrap().counters {
            if let Some(reason) = counter.name.strip_prefix("m4.rq.movement.") {
                *all.entry(reason.to_owned()).or_default() += counter.value;
            }
        }
    }
    all
}

/// A reader WITH a movement, and one with the whole root renamed, get the candidate too:
/// on main both runs list the name, here both publish.
#[test]
fn zz_an_address_with_template_arguments_gets_the_renamed_qualifier() {
    const H: &str = "#pragma once\n#include \"dep/clash.h\"\nnamespace legacy {\n\
        template <class T> constexpr int f(T t) { return t + 1; }\n\
        inline int ap(int (*p)(int)) { return p(1); }\n\
        template <class T> int call(T) { return ap(legacy::f<T>); }\n}\n";
    for (name, dep, state) in [
        ("partial", "namespace legacy { inline int theirs() { return 0; } }\n", "has_movement"),
        ("whole", "\n", "whole_renamed"),
    ] {
        let clash = format!("#pragma once\nnamespace acme {{}}\n{dep}");
        let (root, ended) = run(
            name,
            &[("dep/clash.h", &clash), ("h.h", H)],
            "#include \"h.h\"\nint main() { return legacy::call(1); }\n",
        );
        assert_eq!(ended.0, 0, "{name}: {}", ended.1);
        assert_eq!(movements(&root, &ended), BTreeMap::from([(state.to_owned(), 1)]), "{name}");
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains("return ap(::acme::f<T>); }"), "{name}\n{patch}");
        let before = value_of(&root, "src", &["m.cpp"], STD);
        apply(&root);
        assert_eq!((before, value_of(&root, "src", &["m.cpp"], STD)), (2, 2), "{name}");
    }
}

/// `nothing_moves` has no test: a unit that reads only the read-only part of the old root.
#[test]
fn zz_a_reader_of_the_read_only_part_counts_as_nothing_moves() {
    let (root, ended) = run(
        "nothing-moves",
        &[
            (
                "dep/clash.h",
                "#pragma once\nnamespace legacy { inline int theirs() { return 0; } }\n",
            ),
            ("h.h", "#pragma once\nnamespace legacy {\ninline int g() { return 2; }\n}\n"),
            ("n.cpp", "#include \"dep/clash.h\"\nint other() { return legacy::theirs(); }\n"),
        ],
        "#include \"h.h\"\nint main() { return legacy::g(); }\n",
    );
    assert_eq!(movements(&root, &ended).get("nothing_moves"), Some(&1), "{}", ended.1);
}
