//! WP-379 (`spec/landed/migrate/WP-379.md`): a name in a rebuilt file that P0
//! would edit only because a directive on its route is paired. The `lib/IR`
//! shape: `Function.cpp` writes `using namespace llvm;` and then includes the
//! generated `IntrinsicImpl.inc`, whose definitions are written at file scope
//! through that directive (`Intrinsic::ID Intrinsic::getIntrinsicForClangBuiltin(...)`,
//! `AttributeList Intrinsic::getAttributes(...)`). The per-target intrinsic
//! enumerations are declared in generated headers, so they stay (S1g), while the
//! owned ones move: the generated text, which no edit may touch, names both through
//! `Intrinsic::`.
use super::*;

/// The owned part of `legacy::Intrinsic`: the `ID` type, the target-independent
/// enumeration and the function the generated file defines.
const OWN: &str = "#pragma once\nnamespace legacy {\nint owned_fn();\n\
    namespace Intrinsic {\n#define OWN_INTRINSIC 1\ntypedef unsigned ID;\n\
    enum IndependentIntrinsics : unsigned { not_intrinsic = 0, abs = 1 };\n\
    ID getForBuiltin(const char *name);\n}\n}\n#include \"gen/IntrinsicsT.h\"\n";

/// A generated per-target enumeration (`IntrinsicsX86.h`): its opening is in a
/// rebuilt file, so it stays.
const TARGET: &str = "#pragma once\nnamespace legacy {\nnamespace Intrinsic {\n\
    enum TIntrinsics : unsigned { t_add = 10 };\n}\n}\n";

/// The generated definition (`IntrinsicImpl.inc`, `GET_LLVM_INTRINSIC_FOR_CLANG_BUILTIN`),
/// written at file scope through the includer's directive.
const IMPL: &str = "#ifdef GET_FOR_BUILTIN\n\
    Intrinsic::ID Intrinsic::getForBuiltin(const char *name) {\n\
    return *name == 't' ? unsigned(Intrinsic::t_add) : unsigned(Intrinsic::abs);\n}\n#endif\n";

/// The includer (`Function.cpp`): the directive, then the generated definitions.
const A: &str = "#include \"own.h\"\nusing namespace legacy;\n\
    namespace legacy { int owned_fn() { return 1; } }\n\
    #define GET_FOR_BUILTIN\n#include \"gen/IntrinsicImpl.inc\"\n#undef GET_FOR_BUILTIN\n\
    int user() { return owned_fn() + int(Intrinsic::getForBuiltin(\"t\")); }\n";

/// The generated definition writes `Intrinsic::ID` and `Intrinsic::abs`, which move, and
/// `Intrinsic::t_add`, which stays: no directive of the includer makes `Intrinsic` find
/// all three, so nothing is written, and the run names both generated lines.
#[test]
fn wp379_rebuilt_definition_that_names_both_sides_is_refused() {
    let root = test_root("wp379-impl");
    let files = [
        ("own.h", OWN),
        ("gen/IntrinsicsT.h", TARGET),
        ("gen/IntrinsicImpl.inc", IMPL),
        ("a.cpp", A),
    ];
    let rounds = root.join("rounds");
    let options = [&ONE_PASS[..], &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let ended = wp343_migrate(&root, "c++20", &files, &["a.cpp"], Some("gen"), &options);
    let causes = causes_of(&root, &ended);
    assert_eq!(
        causes,
        [
            "sema_no_member gen/IntrinsicImpl.inc:3",
            "sema_typename_nested_not_found gen/IntrinsicImpl.inc:2",
        ]
    );
}
