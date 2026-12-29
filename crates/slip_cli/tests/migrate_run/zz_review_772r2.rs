//! WP-932, second round: a shape that loses its publication against the base,
//! and a nested opening closed by a macro, which keeps an empty part.

use super::reach_holds::run_between;

const OTHER: &str =
    "#pragma once\nnamespace legacy { struct Other { int v; }; inline int two() { return 2; } }\n";
const MAIN: &str = "#include \"h.h\"\n#include \"other.h\"\nint main() { legacy::Other o{3}; \
                    return o.v + legacy::two() == 5 ? 0 : 1; }\n";

#[test]
fn zz_an_attribute_on_the_staying_opening_does_not_lose_the_other_movers() {
    for (tag, dep, header) in [
        (
            "attr",
            "#pragma once\nnamespace legacy { namespace [[deprecated]] v1 { struct Date {}; } }\n",
            "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy {\nnamespace [[deprecated]] v1 \
             { struct Date; }\nnamespace v1 { struct Rec { int v; }; }\n}\n",
        ),
        (
            "attr-outer",
            "#pragma once\nnamespace legacy { namespace [[deprecated]] a { namespace b { struct \
             Date {}; } } }\n",
            "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy {\nnamespace [[deprecated]] a \
             { namespace b { struct Date; } }\nnamespace a { struct Rec { int v; }; }\n}\n",
        ),
    ] {
        let files = [("dep/dep.h", dep), ("h.h", header), ("other.h", OTHER), ("m.cpp", MAIN)];
        let ran =
            run_between(["legacy", "acme"], &format!("zz-r2-{tag}"), &files, "", "c++20");
        assert!(ran.patch().contains("acme::two()"), "{tag}: {}", ran.out);
    }
}

#[test]
fn zz_a_macro_closed_opening_leaves_no_empty_part_on_the_staying_side() {
    let files = [
        (
            "dep/dep.h",
            "#pragma once\nnamespace legacy { namespace vend { struct Date { int d; }; } }\n",
        ),
        (
            "h.h",
            "#pragma once\n#include \"dep/dep.h\"\n#define OPEN namespace legacy {\n#define END \
             }\nOPEN\nnamespace proj { struct Rec { int v; }; END\nnamespace vend { struct Date; \
             }\n}\n",
        ),
        ("other.h", OTHER),
        ("m.cpp", MAIN),
    ];
    let ran = run_between(["legacy", "acme"], "zz-r2-macro-close", &files, "", "c++20");
    let patch = ran.patch();
    assert!(patch.contains("acme::two()"), "{}", ran.out);
    assert!(!patch.contains("namespace proj { }"), "{patch}");
}
