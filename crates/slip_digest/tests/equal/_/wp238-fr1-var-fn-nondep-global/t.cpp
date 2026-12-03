// std: c++20
#include "side.h"
// WP-238 FR1 variant: non-dependent Function friend in global ns, `::h(C)` vs `h(C)`.
// clang++-19: both resolve to `::h(C)` -> equal.
struct C;
int h(C);
struct C {
#ifdef B
  friend int ::h(C);
#else
  friend int h(C);
#endif
};
