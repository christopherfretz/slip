//! A tie holds a using-directive inside a linkage-specification block. The block
//! cannot be split, so its definition `w` stays, while the declaration of `w` in
//! another file moves. `run` links the image before and after.
use super::*;

const A: &str = "namespace legacy { int f() { return 0; } using namespace detail; }\n\
                 int g();\nint main() { return g(); }\n";
const B: &str = "namespace legacy {\nextern \"C++\" {\nusing namespace detail;\n\
                 int w() { return inner; }\n}\n}\n";
const C: &str = "namespace legacy { int w(); }\nint g() { return legacy::w(); }\n";
const FILES: [(&str, &str); 3] = [("a.cpp", A), ("b.cpp", B), ("c.cpp", C)];

#[test]
fn zz_wp574_a_tie_in_a_linkage_block_splits_no_entity() {
    let image = run("zz-linkage", LADDERS, &FILES, STAY_F);
    assert_eq!(image.runs, 4);
    assert_eq!(image.verdict, "verified", "{}\n{}", image.patch, image.verify);
}

/// A kept function finds an enumerator through a `using enum`. One such unit does not
/// stop the run.
#[test]
fn zz_wp574_a_using_enum_beside_stayers_stops_no_run() {
    let a = "namespace legacy { enum class Q { q0, q1 }; }\n// apart\n// apart\n\
             namespace legacy { int f() { return 0; } using enum Q; int fa() { return (int)q1; } }\n\
             int main() { return legacy::fa(); }\n";
    both("zz-using-enum", &[("a.cpp", a)], "stay legacy::f\nstay legacy::fa\n", |image| {
        assert_eq!(image.runs, 1);
    });
}

/// Holding the first directive keeps the block of the second one, so the second is tied
/// in the next pass. Both ties are listed.
#[test]
fn zz_wp574_a_tie_that_makes_a_tie_keeps_both() {
    let a = "namespace legacy { int f() { return 0; } using namespace detail; }\n// apart\n// apart\n\
             namespace legacy { using namespace detail; using namespace n1; }\n// apart\n// apart\n\
             namespace legacy { using namespace n1; int m() { return sizeof(E); } }\n\
             int main() { return legacy::m(); }\n";
    both("zz-chain", &[("a.cpp", a)], STAY_F, |image| {
        assert_eq!(ties(image), (2, 2));
        accepted(image);
    });
}
