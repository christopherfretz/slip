#include "side.h"
// WP-156 fix round 7 (the sixth review's WA-1): the cause of a template-head
// gap. A non-type parameter's placeholder is constrained on `typename T::X`,
// which Kiln records with no specialisation's row; renaming `n::S::X` to `h`
// makes it find `Base::X`. The instance fails closed on both sides for
// `kiln/template-head-spec-rows`, not the placeholder's cause.
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
template <class T, class U> concept C = sizeof(U) > 0;
template <class T, C<typename T::X> auto V = 1> int ntf() { return V; }
int u = ntf<n::S>();
