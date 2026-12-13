//! WP-379 (`spec/landed/migrate/WP-379.md`): a name in a rebuilt file that P0
//! would edit only because a directive on its route is paired. The `lib/IR`
//! shape: `Function.cpp` writes `using namespace llvm;` and then includes the
//! generated `IntrinsicImpl.inc`, whose definitions are written at file scope
//! through that directive (`Intrinsic::ID Intrinsic::getIntrinsicForClangBuiltin(...)`,
//! `AttributeList Intrinsic::getAttributes(...)`). The per-target intrinsic
//! enumerations are declared in generated headers, so they stay (S1g), and the
//! run pins the definitions the generated bodies name them from. Once those
//! stay, the pair `using namespace ::acme;` would make `Intrinsic` at file scope
//! find `legacy::Intrinsic` and `acme::Intrinsic` (the movers' side the block
//! plan writes), so P0 respelled the definitions' names from the root: refused
//! `rebuilt`, with no pin that could cure it, and the run stopped `pin_none`.
//! The pair is not written instead, as WP-351 does for a declarator Kiln does
//! not certify through a pair.
use super::*;

/// The owned part of `legacy::Intrinsic`: the `ID` type, the target-independent
/// enumeration and the function the generated file defines. A distinct empty
/// reopening moves even after W1 carries the nonempty opening whole.
const OWN: &str = "#pragma once\nnamespace legacy {\nint owned_fn();\n\
    namespace Intrinsic {\ntypedef unsigned ID;\n\
    enum IndependentIntrinsics : unsigned { not_intrinsic = 0, abs = 1 };\n\
    ID getForBuiltin(const char *name);\n}\nnamespace Intrinsic {}\n}\n#include \"gen/IntrinsicsT.h\"\n";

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

/// A round's `sites_by_reason` (or `pin_none_by_reason`) count.
fn round_count(summary: &Value, round: usize, field: &str, reason: &str) -> u64 {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { panic!("{summary:?}") };
    get_field(&rounds[round - 1], field).and_then(|s| get_u64(s, reason)).unwrap_or(0)
}

/// Rounds 1 and 2 pin what the generated text names and cannot respell (the
/// definition and `ID`, then the enumeration its body names), each refusal with a
/// pin. Round 2's file-scope names through the pair are not refused: the pair is
/// not written, so `Intrinsic` finds `legacy::Intrinsic` alone and the generated
/// text stays as the build writes it. Round 3 is refusal-free; Clang accepts the
/// image and verify reports only the unpaired directive's nomination.
#[test]
fn wp379_rebuilt_definition_through_a_pair_unpairs_it() {
    let (patch, report, summary) = wp343_run_rebuilt(
        "wp379-impl",
        &[
            ("own.h", OWN),
            ("gen/IntrinsicsT.h", TARGET),
            ("gen/IntrinsicImpl.inc", IMPL),
            ("a.cpp", A),
        ],
        &["a.cpp"],
        true,
        Some("gen"),
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(3), "{summary:?}");
    // Round 1: the definition's three names, each pinning a mover it names.
    assert_eq!(round_count(&summary, 1, "sites_by_reason", "rebuilt"), 3, "{summary:?}");
    // Round 2: only `Intrinsic::abs` in the body (its enumeration moves); the
    // definition's file-scope names are no longer refused with no pin.
    assert_eq!(round_count(&summary, 2, "sites_by_reason", "rebuilt"), 1, "{summary:?}");
    for round in 1..=3 {
        assert_eq!(
            round_count(&summary, round, "pin_none_by_reason", "rebuilt"),
            0,
            "round {round}: {summary:?}"
        );
    }
    // The generated files are not edited; the directive is kept, not paired, and
    // the mover the includer names through it is written from the root.
    assert!(!patch.contains("--- gen/"), "{patch}");
    assert!(!patch.contains("using namespace ::acme;"), "{patch}");
    assert!(patch.contains("\n using namespace legacy;\n"), "{patch}");
    assert!(patch.contains("\n+int user() { return ::acme::owned_fn() + "), "{patch}");
    let Some(Value::Array(groups)) = get_field(get_field(&report, "findings").unwrap(), "groups")
    else {
        panic!("{report:?}")
    };
    let names: Vec<_> = groups.iter().filter_map(|g| get_str(g, "name")).collect();
    assert!(names.iter().all(|n| n.starts_with("<using_directive legacy")), "{names:?}\n{patch}");
}
