#include "side.h"
// WP-156 fix round 5 (WA-B): a dependent template in a placeholder's
// type-constraint; renaming `n::S::Z` makes it find `Base::Z`. Since Kiln
// WP-3919/WP-3920 (`310ab1089`, pin `ad39b2f43`), Kiln records the
// per-specialisation `SpecRef` row, so the operand unit is determinate (`differ`).
struct Base { template <class> struct Z { int m; }; };
namespace n { struct S : Base {
#ifndef B
  template <class> struct Z { int m; };
#else
  template <class> struct h { int m; };
#endif
}; }
template <class T, class U> concept C = sizeof(U) > 0;
template <class T> int fb() { C<typename T::template Z<int>> auto v = 0; return v; }
int u = fb<n::S>();
