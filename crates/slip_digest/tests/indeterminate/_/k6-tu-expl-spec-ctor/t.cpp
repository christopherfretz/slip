#include "side.h"
// std: c++20
// WP-191 fix round 5 (Kiln K-e1, re-check e SL-e1): re-check e's e2,
// its first case. The explicit specialization keeps the template's
// `explicit(expr)`, evaluated for `a::X` (clang and gcc): `a::X`
// converts to `S` here, and not once `a` declares a better `operator==`
// returning `false`. Kiln reads the specialization as not explicit.
// Every unit of the TU is refused (`walk::refuse_k6_tu`).
namespace a { struct X {}; }
template <class T> constexpr bool operator==(const T&, const T&) { return true; }
struct S { template <class U> constexpr explicit(!(U{} == U{})) S(U) {} };
template <> constexpr S::S(a::X) {}
constexpr bool vconv = __is_convertible(a::X, S);
#ifdef PROOF
static_assert(vconv);
#endif
