#include "side.h"
// digest §4.3 "Local objects in a key" (WP-354): an unrelated variable added
// before the decomposition takes Kiln's local index 0, so the decomposition's
// index, and the key that names its binding, move with it. The owner's own
// stream changes too (`changed f`): Kiln numbers a function's variables in
// declaration order, as the owner's ordinals do.
template <class U, class V = U> constexpr bool usable = true;
template <class T> int f(T t) {
#ifdef B
  int z = 0;
#endif
  auto [x, y] = t;
  if constexpr (usable<decltype(x)>) return 1;
  return 0;
}
