//! WP-1034 (`spec/landed/migrate/WP-1034.md`): a relative qualifier of the file before a last
//! name that a macro spells is requalified, and the one pass publishes the image.
use super::equal_undecided::{Case, compilers, moved};
use super::one_pass::ONE_PASS;
use super::*;

/// The library, which is read-only and stays in `legacy`.
const LIB: &str = "#pragma once\n\
                   namespace legacy::vend {\n\
                   enum Id { real_id = 1, other_id = 2 };\n\
                   }\n\
                   #define ALIAS_ID other_id\n";
const MAIN: &str = "#include \"dep/lib.h\"\n\
                    namespace legacy::proj {\n\
                    inline int f() { return vend::real_id; }\n\
                    inline int g() { return vend::ALIAS_ID; }\n\
                    }\n\
                    int main() { return legacy::proj::f() + legacy::proj::g() == 3 ? 0 : 1; }\n";

/// Before this package `vend::ALIAS_ID` stayed as written, `vend` was not found from
/// `acme::proj`, and nothing was published.
#[test]
fn wp1034_a_qualifier_before_a_macro_spelled_last_name_is_published() {
    let case = Case::new("wp1034", &[("dep/lib.h", LIB), ("m.cpp", MAIN)]);
    for compiler in compilers() {
        let ran = case.run(&compiler, "gnu++23", ONE_PASS);
        moved(&ran, &compiler, "gnu++23", [0, 0]);
        for line in [
            "+inline int f() { return ::legacy::vend::real_id; }",
            "+inline int g() { return ::legacy::vend::ALIAS_ID; }",
        ] {
            assert!(ran.patch.lines().any(|l| l == line), "{line}: {}", ran.patch);
        }
        assert!(!ran.patch.contains("lib.h"), "{}", ran.patch);
    }
}
