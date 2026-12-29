//! An inline opening that only stays, written again without `inline` by a
//! reopening that moves (WP-932). The image must not lose what moves elsewhere.

use super::reach_holds::run_between;

#[test]
fn zz_a_reopening_without_inline_does_not_lose_the_other_movers() {
    let files = [
        (
            "dep/lib.h",
            "#pragma once\nnamespace legacy { inline namespace v1 { struct Date { int d; }; } }\n",
        ),
        (
            "h.h",
            "#pragma once\n#include \"dep/lib.h\"\nnamespace legacy {\ninline namespace v1 { \
             struct Date; }\nnamespace v1 { struct Rec { int v; }; }\n}\n",
        ),
        (
            "g.h",
            "#pragma once\nnamespace legacy { struct Other { int v; }; inline int two() { return \
             2; } }\n",
        ),
        (
            "m.cpp",
            "#include \"h.h\"\n#include \"g.h\"\nint main() { legacy::Other o{3}; return o.v + \
             legacy::two() == 5 ? 0 : 1; }\n",
        ),
    ];
    let ran = run_between(["legacy", "acme"], "zz-inline", &files, "", "c++17");
    assert!(ran.patch().contains("acme::two()"), "{}", ran.out);
}

/// Control: `inline` on both openings.
#[test]
fn zz_control_inline_on_both_openings() {
    let files = [
        (
            "dep/lib.h",
            "#pragma once\nnamespace legacy { inline namespace v1 { struct Date { int d; }; } }\n",
        ),
        (
            "h.h",
            "#pragma once\n#include \"dep/lib.h\"\nnamespace legacy {\ninline namespace v1 { \
             struct Date; }\ninline namespace v1 { struct Rec { int v; }; }\n}\n",
        ),
        (
            "g.h",
            "#pragma once\nnamespace legacy { struct Other { int v; }; inline int two() { return \
             2; } }\n",
        ),
        (
            "m.cpp",
            "#include \"h.h\"\n#include \"g.h\"\nint main() { legacy::Other o{3}; return o.v + \
             legacy::two() == 5 ? 0 : 1; }\n",
        ),
    ];
    let ran = run_between(["legacy", "acme"], "zz-inline-control", &files, "", "c++17");
    assert!(ran.patch().contains("acme::two()"), "{}", ran.out);
}

/// A macro writes the head of the root and of a nested namespace: the cut stays
/// at the first mover, and the class is published.
#[test]
fn zz_a_macro_written_nested_opening_keeps_the_cut_at_the_first_mover() {
    let files = [
        (
            "dep/lib.h",
            "#pragma once\nnamespace legacy { namespace vend { struct Date { int d; }; } }\n",
        ),
        (
            "h.h",
            "#pragma once\n#include \"dep/lib.h\"\n#define OPEN namespace legacy {\n#define NS(n) \
             namespace n {\nOPEN\nNS(proj) struct Rec { legacy::vend::Date *p; int v; }; }\n\
             namespace vend { struct Date; }\n}\n",
        ),
        (
            "m.cpp",
            "#include \"h.h\"\nint main() { legacy::vend::Date d{3}; legacy::proj::Rec r{&d, 4}; \
             return r.p->d + r.v == 7 ? 0 : 1; }\n",
        ),
    ];
    let ran = run_between(["legacy", "acme"], "zz-macro-nest", &files, "", "c++17");
    assert!(ran.patch().contains("namespace acme { namespace proj {"), "{}", ran.out);
}
