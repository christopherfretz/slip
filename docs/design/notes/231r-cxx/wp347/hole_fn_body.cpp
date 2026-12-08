#include "../head.h"
// WP-347: `hole_member`'s declarator in a function template's body.
template <class T> int f() {
#ifdef PROOF
  static_assert(!__is_same(typename T::X, Base::X), "binds Base::X");
#endif
  void (*(*cb)(int (*q[sizeof(typename T::X)])(int)))(typename T::X) = nullptr; return cb ? 1 : 0; }
int u = f<n::S>();
