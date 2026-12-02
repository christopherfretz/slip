#include "side.h"
// WP-156 fix round 7 (the sixth review's WA-1): a dependent name in a
// 2-level member template-head non-type parameter; renaming `n::S::X` makes
// it find `Base::X`. Since Kiln WP-3919/WP-3920 (`310ab1089`, pin
// `ad39b2f43`), Kiln records the per-specialisation `SpecRef` row, so the
// pair is determinate (`differ`).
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
