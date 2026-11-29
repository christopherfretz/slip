#include "side.h"
// WP-156 fix round 5 (the fifth review's d27, a control for WA-B): a name in a
// placeholder's type-constraint in a function template that is not dependent.
// `n::S::X` binds `n::S::X` on side A and the base's `Base::X` on side B. The
// pattern's own row is in the T4 slot and written; the specialisation is not
// refused (`kiln/placeholder-constraint-spec-rows` is for a dependent name only).
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#endif
}; }
template <class T, class U> concept C = sizeof(U) > 0;
template <class T> int fb() { C<n::S::X> auto v = 0; return v; }
int u = fb<int>();
