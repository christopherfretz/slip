#include "side.h"
// WP-156 fix round 7 (the sixth review's WA-1): a dependent name in a
// template-head or in a deduction guide's explicit-specifier has no
// specialisation's row (Kiln §18.9); renaming `n::S::X` makes it find
// `Base::X`. Every instance fails closed (`kiln/template-head-spec-rows`)
// until Kiln's K1 records the rows.
// A member template's own non-type parameter (the enable_if idiom).
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
template <class T, class U> concept C = sizeof(U) > 0;
template <bool, class = void> struct EI {};
template <class U> struct EI<true, U> { using type = U; };
template <class P> struct M2 { template <class T, typename EI<(sizeof(typename T::X) > 0), int>::type = 0> static int g(T) { return 0; } };
int u = M2<int>::g(n::S{});
