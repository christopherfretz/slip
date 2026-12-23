//! KNOWN WRONG, and WP-698 is to treat it: all three modes publish an image
//! that gives another value with Clang, and `slip verify` calls it verified.
//!
//! In a function template a local class has its parameter `T` as a base. The
//! qualifier of `l.In::IB::m()` names the namespace `In`, which stays, so the
//! move writes `l.::legacy::In::IB::m()`. By reading, not traced: Clang looks
//! `In` up again in `T` when the template is instantiated, and finds the class
//! `T::In` there. The front end binds it at the definition, so no row differs.
//! GCC gives the same value before and after.
use super::lost_candidate::{Program, published_values};

const DEPENDENCY: &str = "namespace legacy {
struct B { int m() { return 4; } };
struct OB { int m() { return 50; } };
namespace In { typedef B IB; }
}
";
const LOCAL: &str = "namespace legacy {
struct Hides : OB { struct In { typedef OB IB; }; };
struct Plain { };
template <class T> int local(T) { struct L : T, In::IB { } l; return l.In::IB::m(); }
}
int main() { return legacy::local(legacy::ARGUMENT{}); }
";

/// The dependency's part stays, and the class `T::In` hides the namespace or
/// there is none.
#[test]
fn known_wrong_a_qualifier_that_a_dependent_base_hides_is_replaced() {
    let program = |name, argument: &str| Program {
        name,
        dep: format!("#pragma once\n{DEPENDENCY}"),
        main: format!("#include \"dep/dep.h\"\n{}", LOCAL.replace("ARGUMENT", argument)),
        older: true,
    };
    let programs =
        [(program("hides", "Hides"), [50, 4], [4, 4]), (program("plain", "Plain"), [4, 4], [4, 4])];
    for image in published_values("local-base", &programs) {
        assert!(image.contains("return l.::legacy::In::IB::m();"), "{image}");
    }
}

/// `In` moves too, and the qualifier is left as it is.
#[test]
fn a_qualifier_that_a_dependent_base_hides_is_kept_if_all_moves() {
    let program = Program {
        name: "all-moves",
        dep: "#pragma once\n".to_owned(),
        main: format!("{DEPENDENCY}{}", LOCAL.replace("ARGUMENT", "Hides")),
        older: true,
    };
    for image in published_values("local-base", &[(program, [50, 50], [4, 4])]) {
        assert!(image.contains("return l.In::IB::m();"), "{image}");
    }
}
