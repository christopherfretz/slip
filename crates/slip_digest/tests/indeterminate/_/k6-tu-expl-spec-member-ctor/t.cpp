#include "side.h"
// std: c++20
// WP-191 fix round 5 (Kiln K-e1, re-check e SL-e1): re-check e's e2,
// its second case: `template <> template <>` of a member constructor
// template. Every unit of the TU is refused (`walk::refuse_k6_tu`).
namespace a { struct X {}; }
template <class T> constexpr bool operator==(const T&, const T&) { return true; }
template <class T> struct M { template <class U> constexpr explicit(!(U{} == U{})) M(U) {} };
template <> template <> constexpr M<int>::M(a::X) {}
constexpr bool vconvm = __is_convertible(a::X, M<int>);
#ifdef PROOF
static_assert(vconvm);
#endif
