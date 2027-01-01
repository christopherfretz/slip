//! Review probe. A read-only opening of a namespace of the old root holds only a
//! using-directive, which has no ownership row. The reader finds a function through it,
//! in read-only text after its own directive. Another file declares a stayer there.
use super::wp571_split::migrate_limited;
use super::wp636_stays::same_value;
use super::wp1088_directive_under_the_judge::OPTIONS;

#[test]
fn zz_a_read_only_using_directive_that_the_reader_finds_through_keeps_the_directive() {
    let files = [
        (
            "dep/dep.h",
            "#pragma once\nnamespace acme { struct Ref { int n; }; inline int helper() { return 2; } }\n",
        ),
        (
            "dep/open.h",
            "#pragma once\n#include \"dep.h\"\nnamespace legacy { namespace df { namespace test { using namespace acme; } } }\n",
        ),
        ("dep/tail.h", "#pragma once\ninline int tail() { return df::test::helper(); }\n"),
        ("res.h", "#pragma once\nnamespace neu { struct Resident {}; }\n"),
        (
            "base.h",
            "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy { using acme::Ref; namespace df { struct X { int v = 1; }; } }\n",
        ),
        (
            "fixture.h",
            "#pragma once\nnamespace legacy { namespace df { namespace test { struct Fixture { int f = 0; }; struct Mover {}; } } }\n",
        ),
        (
            "other.cpp",
            "#include \"res.h\"\n#include \"fixture.h\"\nint other() { legacy::df::test::Mover m; (void)m; return legacy::df::test::Fixture{}.f; }\n",
        ),
    ];
    let main = "#include \"res.h\"
#include \"base.h\"
#include \"dep/open.h\"
using namespace legacy;
#include \"dep/tail.h\"
int main() { Ref r{1}; df::X x; return r.n - x.v + tail() - 2; }
";
    let options = [&OPTIONS[..], &["--from", "legacy", "--to", "neu"]].concat();
    for standard in ["c++20", "c++23"] {
        let flag = format!("-std={standard}");
        let tag = format!("zz-ro-udir-{standard}");
        let steps = "stay legacy::df::test::Fixture\n";
        let run = migrate_limited("8", &[&flag], &tag, main, &files, steps, &options);
        assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
        same_value(standard, &run.root, &run.summary, 0);
    }
}
