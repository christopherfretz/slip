// std: c++20
#include "side.h"
// WP-211 (D4 pin): a non-dependent name K inside a dependent decltype(U{}, K)*
// in a friend class template head inside a class template (so U is depth 1 and
// the DecltypeType is not shared with depth-0 N::X) is walked inside
// `write_type` (`type_nesting > 0`). `operands::mark_in_head` must NOT mark
// inside a type digest, so K stays unmet and appears as a site-9 entry in
// `N::S::<friend N::X>::<operands>` on both sides. Removing `type_nesting == 0`
// (mutant D4) marks K and drops `N::S::<friend N::X>::<operands>`.
// WP-218: Kiln WP-3781 leaves an unqualified friend class template of a
// class template unlinked at the pattern (ledger row 47: Slip keys it in its
// class and fails closed), so side A spells the friend `::N::X`; the
// unqualified spelling is the differ pair
// `wp211-d4-head-dependent-decltype-unqualified`.
namespace N {
constexpr int K = 1;
template<class U, decltype(U{}, K)* p> struct X;
template<class V> struct S {
#ifdef B
  template<class U, decltype(U{}, K)* p> friend struct N::X;
#else
  template<class U, decltype(U{}, K)* p> friend struct ::N::X;
#endif
};
}
