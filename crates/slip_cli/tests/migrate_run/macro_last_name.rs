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
        assert!(!ran.patch.contains("+++ dep/lib.h"), "{}", ran.patch);
    }
}

/// One header, two units: in `m.cpp` a macro spells the last name, and `b.cpp` has an enumerator
/// of that name. One offers the qualifier and the other the whole name; the name is written once.
#[test]
fn wp1034_a_last_name_that_only_one_reader_has_from_a_macro_is_published() {
    let lib = "#pragma once\n\
               namespace legacy::vend {\n\
               #ifdef PLAIN\n\
               enum Id { real_id = 1, ALIAS_ID = 2 };\n\
               #else\n\
               enum Id { real_id = 1, other_id = 2 };\n\
               #define ALIAS_ID other_id\n\
               #endif\n\
               }\n";
    let header = "#pragma once\n\
                  #include \"dep/lib.h\"\n\
                  namespace legacy::proj {\n\
                  static inline int g() { return vend::ALIAS_ID; }\n\
                  }\n";
    let main = "#include \"h.h\"\nint b();\n\
                int main() { return legacy::proj::g() + b() == 4 ? 0 : 1; }\n";
    let other = "#define PLAIN\n#include \"h.h\"\nint b() { return legacy::proj::g(); }\n";
    let files = [("dep/lib.h", lib), ("h.h", header), ("b.cpp", other), ("m.cpp", main)];
    let case = Case::new("wp1034-two", &files);
    for compiler in compilers() {
        let ran = case.run(&compiler, "gnu++23", ONE_PASS);
        moved(&ran, &compiler, "gnu++23", [0, 0]);
        let readers = get_u64(get_field(&ran.summary, "emitted_readers").unwrap(), "readers");
        assert_eq!(readers, Some(2), "{}", ran.at);
        let line = "+static inline int g() { return ::legacy::vend::ALIAS_ID; }";
        assert!(ran.patch.lines().any(|l| l == line), "{}", ran.patch);
    }
}
