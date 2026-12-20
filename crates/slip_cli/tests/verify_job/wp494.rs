//! WP-494. Additional pairs for the same migration as WP-493. Only the
//! namespace marked `@` moves. Declarations in stay.h stay put. The
//! stringized case also uses WP-493's overlay for the changed spelling.

pub(super) struct Pair {
    pub name: &'static str,
    pub stays: &'static str,
    pub source: &'static str,
    pub expected: Expected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Expected {
    Refused(Difference),
    ByOutcome(Attempt),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Difference {
    ProducedPartial,
    SelectedOverload,
    ConvertedArgument,
    EnclosingSelection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Attempt {
    ConstraintVsNoViableCallee,
    MismatchVsNoViableCallee,
    OneSided,
    ZeroToOne,
    OneToZero,
    ChangedArguments,
    UnresolvedRoutes,
}

use Attempt::*;
use Difference::*;
use Expected::{ByOutcome, Refused};

// Both specializations give Read the same array bound. Going through a
// variable template gives Kiln a complete selection place in the alias.
const PARTIAL: &str = "namespace @ { struct X {}; }
template<class T, class = void> constexpr int pick = 0;
template<class T> constexpr int pick<T, decltype(helper(T{}))> = 0;
template<class T> using Read = int[pick<T> + 1];
using R = Read<@::X>;
";

const PROBE: &str = "namespace @ { struct X {}; }
template<class T> auto probe(T x) -> decltype(helper(x));
int probe(...);
int use(@::X x) { return probe(x); }
";

pub(super) const PAIRS: &[Pair] = &[
    // Read<X> delegates to the selected partial pre and merely attempts it post.
    Pair {
        name: "wp494_produced_partial_becomes_attempt",
        stays: "namespace old_root { void helper(...); }",
        source: PARTIAL,
        expected: Refused(ProducedPartial),
    },
    // Pre reaches the unsatisfied constraint. Post fails at helper first.
    // This and the next pair must list both failure classes. Each failed
    // partial remains an attempt and Read still produces int[1].
    Pair {
        name: "wp494_constraint_vs_no_viable_callee",
        stays: "namespace old_root { void helper(...); }",
        source: "namespace @ { struct X {}; }
template<class T, class = void> constexpr int pick = 0;
template<class T> requires false constexpr int pick<T, decltype(helper(T{}))> = 0;
template<class T> using Read = int[pick<T> + 1];
using R = Read<@::X>;
",
        expected: ByOutcome(ConstraintVsNoViableCallee),
    },
    // The return type of helper pre is int. The primary's default is void.
    // Both partial matches fail and both primary specializations win.
    Pair {
        name: "wp494_mismatch_vs_no_viable_callee",
        stays: "namespace old_root { int helper(...); }",
        source: PARTIAL,
        expected: ByOutcome(MismatchVsNoViableCallee),
    },
    // The same T::missing fails twice. The selected call in Read changes
    // from the ADL overload to the ellipsis, both returning int.
    Pair {
        name: "wp494_equal_failure_different_selected_overload",
        stays: "struct Base {};
namespace old_root { int choose(const Base&); }
int choose(...);
template<class T> typename T::missing choose(T);",
        source: "namespace @ { struct X : Base {}; }
template<class T> using Read = decltype(choose(T{}));
using R = Read<@::X>;
",
        expected: Refused(SelectedOverload),
    },
    // The written width(T{}) and the final int agree, but the produced
    // alias delegated to by Read changes from Same<2UL> to Same<1UL>.
    Pair {
        name: "wp494_equal_written_form_different_converted_argument",
        stays: "struct Base {};
namespace old_root { constexpr int width(const Base&) { return 2; } }
constexpr int width(...) { return 1; }",
        source: "namespace @ { struct X : Base {}; }
template<unsigned long> struct Box { using type = int; };
template<unsigned long N> using Same = typename Box<N>::type;
template<class T> using Read = Same<width(T{})>;
using R = Read<@::X>;
",
        expected: Refused(ConvertedArgument),
    },
    // Losing helper makes choose<X> fail. Read therefore selects the
    // ellipsis post. A successful deduction pre leaves no deduction key.
    Pair {
        name: "wp494_attempt_changes_enclosing_selection",
        stays: "namespace old_root { int helper(...); }",
        source: "namespace @ { struct X {}; }
template<class T> auto choose(T x) -> decltype(helper(x));
int choose(...);
template<class T> using Read = decltype(choose(T{}));
using R = Read<@::X>;
",
        expected: Refused(EnclosingSelection),
    },
    // The alias selects the ellipsis twice. Only pre attempts the template.
    Pair {
        name: "wp494_one_sided_attempt_equal_enclosing_selection",
        stays: "namespace old_root { template<class T> typename T::bad choose(T); }
int choose(...);",
        source: "namespace @ { struct X {}; }
template<class T> using Read = decltype(choose(T{}));
using R = Read<@::X>;
",
        expected: ByOutcome(OneSided),
    },
    // The exact diagnostic changes between sema_undeclared_var_use and
    // sema_ovl_no_viable_function_in_call. Both give NoViableCallee.
    Pair {
        name: "wp494_zero_to_one_nonviable_callee",
        stays: "namespace new_root { int helper(int); }",
        source: PROBE,
        expected: ByOutcome(ZeroToOne),
    },
    Pair {
        name: "wp494_one_to_zero_nonviable_callee",
        stays: "namespace old_root { int helper(int); }",
        source: PROBE,
        expected: ByOutcome(OneToZero),
    },
    // The failed operator template deduces char[4] then char[16]. The
    // selected member and the claimed function pointer stay the same.
    Pair {
        name: "wp494_changed_attempt_argument",
        stays: "namespace old_root {
struct sink { sink &operator<<(const volatile char *); };
template<class T> typename T::bad operator<<(sink &, const T &);
extern int (*f)();
}
#define CHECK(x) do { old_root::sink s; if (x) s << #x; } while (0)",
        source: "namespace @ { void t() { CHECK(f()); } }",
        expected: ByOutcome(ChangedArguments),
    },
    // Two unresolved ADL routes become one. Even the exact diagnostic is
    // unchanged, so a listed difference must cover the routes themselves.
    Pair {
        name: "wp494_unresolved_routes_only",
        stays: "namespace base { struct B {}; int helper(int); }
namespace old_root { int helper(double); }",
        source: "namespace @ { struct X : base::B {}; }
template<class T> auto probe(T x) -> decltype(helper(x));
int probe(...);
int use(@::X x) { return probe(x); }
",
        expected: ByOutcome(UnresolvedRoutes),
    },
];
