#include "side.h"
// WP-156 fix round 7 (a control for WA-1): a name in a template-head that is
// not dependent. `n::S::X` binds `n::S::X` on side A and the base's `Base::X`
// on side B; the template-head's entry is not refused
// (the head's per-specialisation rows are for a dependent name only).
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#endif
}; }
template <class T, class U> concept C = sizeof(U) > 0;
template <class T, C<n::S::X> auto V = 1> int ntc() { return V; }
int u = ntc<int>();
