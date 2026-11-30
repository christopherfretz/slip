// std: c++20
#include "side.h"
// WP-211 (D4 pin): a non-dependent name K inside a dependent decltype(U{}, K)*
// in a friend class template head inside a class template (so U is depth 1 and
// the DecltypeType is not shared with depth-0 N::X) is walked inside
// `write_type` (`type_nesting > 0`). `operands::mark_in_head` must NOT mark
// inside a type digest, so K stays unmet and appears as a site-9 entry in
// `N::S::<friend N::X>::<operands>` on both sides. Removing `type_nesting == 0`
// (mutant D4) marks K and drops `N::S::<friend N::X>::<operands>`.
namespace N {
constexpr int K = 1;
template<class U, decltype(U{}, K)* p> struct X;
template<class V> struct S {
#ifdef B
  template<class U, decltype(U{}, K)* p> friend struct N::X;
#else
  template<class U, decltype(U{}, K)* p> friend struct X;
#endif
};
}
