//! Probe tests for WP-571, second review round. `migrate` builds and runs the
//! sources and the published image and compares what they return.
use super::wp571_split::{LADDERS, OPEN, migrate};

const TYPES: &str = "#pragma once\nnamespace legacy { struct N { int n; }; \
                     template<class T> int hv(T) { return 9; } \
                     template<class T> int look(T t) { return hv(t); } }\n";

/// `hv` is split: `m.cpp` declares `acme::hv` and defines `legacy::hv`, and
/// `b.cpp` declares `legacy::hv`. With C linkage no row says so. `look` in
/// `b.cpp` then calls the generic overload, and the program returns 9, not 3.
fn split_across_files(linkage: &str) -> (String, String) {
    let main = format!(
        "{OPEN}#include \"n.h\"\n\
         #define BOTH(M) OPEN {{ {linkage} int hv(N); }} namespace M {{ {linkage} int hv(N a) {{ return a.n; }} }}\n\
         BOTH(legacy)\nint go();\nint main() {{ return go(); }}\n"
    );
    let caller = format!(
        "{OPEN}#include \"n.h\"\n\
         #define D(M) OPEN {{ {linkage} int id(); }} namespace M {{ {linkage} int hv(N); {linkage} int id() {{ return 1; }} }}\n\
         D(legacy)\nint go() {{ return legacy::look(legacy::N{{3}}); }}\n"
    );
    (main, caller)
}

#[test]
fn zz_wp571_a_c_linkage_split_must_not_change_a_call() {
    let (main, caller) = split_across_files("extern \"C\"");
    migrate("zz-c-split", &main, &[("b.cpp", &caller), ("n.h", TYPES)], "", LADDERS, None);
}

/// The control: with C++ linkage the split is refuted and nothing is published.
#[test]
fn zz_wp571_the_same_split_with_cxx_linkage_publishes_nothing() {
    let (main, caller) = split_across_files("");
    let run =
        migrate("zz-cxx-split", &main, &[("b.cpp", &caller), ("n.h", TYPES)], "", LADDERS, None);
    assert_eq!(run.stop(), "split_unverified", "{:?}", run.summary);
    assert!(run.patch.is_empty(), "{}", run.patch);
}

/// No text is stringized. `hv` stays because a macro argument names its
/// namespace, its parameter type and `look` move, and `look` calls the
/// generic overload.
#[test]
fn zz_wp571_an_overload_held_by_a_macro_argument_changes_a_call() {
    let main = format!(
        "{TYPES}#define DEF(M) namespace M {{ int hv(N a) {{ return a.n; }} }}\nDEF(legacy)\n\
         int main() {{ return legacy::look(legacy::N{{3}}); }}\n"
    );
    migrate("zz-argument-stay", &main, &[], "", LADDERS, None);
}

/// One macro delivers both openings and the definition is also stringized,
/// so planning keeps `hv` before any edit and no split is ever recorded.
/// `N` and `look` move, and `look` calls the generic overload: 3 before, 9
/// after. Main publishes an image of this program that does not link.
#[test]
fn zz_wp571_a_stay_that_avoids_a_split_must_not_change_a_call() {
    let main = format!(
        "{OPEN}{}{TYPES}\
         #define BOTH OPEN {{ int hv(N); }} WRAP(namespace legacy {{ int hv(N a) {{ return a.n; }} }})\nBOTH\n\
         int main() {{ return legacy::look(legacy::N{{3}}); }}\n",
        super::wp571_split::WRAP
    );
    migrate("zz-planned-stay", &main, &[], "", LADDERS, None);
}
