#include "side.h"
// digest §4.3 "Local objects in a key" (WP-354): an unrelated variable added
// after the decomposition, or inside a lambda before it (a call operator
// numbers its own locals), leaves the decomposition's Kiln local index as it
// was: the owner changes and the key that names the binding does not.
template <class U, class V = U> constexpr bool usable = true;
template <class T> int f(T t) {
#ifdef B
  [] { int z = 0; return z; }();
#endif
  auto [x, y] = t;
  if constexpr (usable<decltype(x)>) return 1;
#ifdef B
  int w = 0;
  return w;
#endif
  return 0;
}
