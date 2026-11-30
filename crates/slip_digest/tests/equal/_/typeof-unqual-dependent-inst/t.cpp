// std: c++20
#include "side.h"
// PR #61 FR1 (SF-3): dependent `__typeof_unqual__(T)` and `__typeof_unqual__(t)`
// in instantiated positions, same on both sides (determinate and equal).
template <class T> struct Q {
  static constexpr int n = __is_same(__typeof_unqual__(T), int);
  static T t;
  using u = __typeof_unqual__(t);
};
int z1 = Q<const int>::n;
Q<const int>::u z2;
static_assert(Q<const int>::n == 1);
static_assert(__is_same(Q<const int>::u, int));
