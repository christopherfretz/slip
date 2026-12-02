#include "side.h"
// WP-156 fix round 5 (WA-B): a dependent type or template in a placeholder's
// type-constraint; renaming `n::S::X` makes it find `Base::X`. Since Kiln
// WP-3919/WP-3920 (`310ab1089`, pin `ad39b2f43`), Kiln records the
// per-specialisation `SpecRef` row, so the pair is determinate (`differ`).
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
template <class T, class U> concept C = sizeof(U) > 0;
template <class T> struct G { static int f() { C<typename T::X> auto v = 0; return v; } };
int u = G<n::S>::f();
