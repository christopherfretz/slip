//! Probes for WP-783 (`spec/verify.md` §2.1, §9.2): two conditions of the rule
//! that no test of the package fails without.
use std::fs;

use super::{case_scratch::Scratch, common, path_str, run};

const LIB: &str = "#pragma once\nnamespace lib { inline int q(long) { return 1; } }\n\
                   #define USE() using ::lib::q;\n";

fn image(tag: &str, rule: &str, files: &[(&str, &str, &str)]) -> super::Run {
    let work = Scratch::from_root(common::work_root, tag).unwrap().canonicalized().unwrap();
    for (name, pre, post) in files {
        for (side, text) in [("pre", pre), ("post", post)] {
            let path = work.join(side).join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }
    fs::write(work.join("std"), "c++17\n").unwrap();
    fs::write(work.join("rule"), rule).unwrap();
    run(path_str(&work), &work)
}

/// `Walk::only_by_inclusion`: an owned file that a read-only header includes
/// keeps `namespace legacy { USE() }`. The rule line keeps the shadow and says
/// nothing of the using-declaration, so the run is not verified.
#[test]
fn zz_wp783_a_using_declaration_left_behind_by_inclusion_is_stale() {
    let wrap = "#pragma once\n#include \"d.h\"\n#include \"../inc/l.h\"\n";
    let left = "#pragma once\nnamespace legacy { USE() }\n";
    let main = "#include \"dep/w.h\"\nnamespace legacy { inline int go() { return 3; } }\n\
                int main() { return legacy::go(); }\n";
    let moved = main.replace("legacy", "acme");
    let files = [
        ("dep/d.h", LIB, LIB),
        ("dep/w.h", wrap, wrap),
        ("inc/l.h", left, left),
        ("m.cpp", main, &*moved),
    ];
    let shadow = "relocate legacy => :: acme\nkept legacy::<shadow lib::q(long)>\n";
    let result = image("zz-wp783-left", shadow, &files);
    assert!(result.refused.is_empty() && result.declare_error.is_none(), "{result:?}");
    assert_eq!(result.verdict, "not_verified", "{result:?}");
    // With a line for it too, the same image is verified.
    let both = format!("{shadow}kept legacy::<using ::lib::q>\n");
    let result = image("zz-wp783-left-both", &both, &files);
    assert!(result.accepted(), "{result:?}");
}

/// The translation unit is a namespace scope too: `USE()` at global scope is
/// owned, so `declare` says that it is at global scope, not that it is a
/// dependency entity.
#[test]
fn zz_wp783_a_using_declaration_at_global_scope_is_owned() {
    let main = "#include \"dep/d.h\"\nUSE()\nnamespace legacy { inline int go() { return q(1); } }\n\
                int main() { return legacy::go(); }\n";
    let moved = main.replace("legacy", "acme");
    let rule = "relocate legacy => :: acme\nexisting <using ::lib::q>\n";
    let files = [("dep/d.h", LIB, LIB), ("m.cpp", main, &*moved)];
    let result = image("zz-wp783-global", rule, &files);
    let error = result.declare_error.expect("the line is refused");
    assert_eq!(error, "refused: existing <using ::lib::q>");
}
