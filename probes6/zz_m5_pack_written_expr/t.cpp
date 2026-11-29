#include "side.h"
// D5 probe: K1 inside a pack argument in a dependent context.
template <bool... Bs> struct V { static constexpr int n = (0 + ... + Bs); };
template <class T> struct H {
#ifdef B
  int m[V<__is_same(__typeof_unqual__(_Atomic int), int), sizeof(T) == 0>::n + 1];
#else
  int m[V<false, sizeof(T) == 0>::n + 1];
#endif
};
H<int> h;
#ifdef PROOF
#ifdef B
static_assert(sizeof(h) == 2 * sizeof(int));
#else
static_assert(sizeof(h) == sizeof(int));
#endif
#endif
