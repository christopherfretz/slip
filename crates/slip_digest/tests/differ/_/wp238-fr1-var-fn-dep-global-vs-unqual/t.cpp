// std: c++20
#include "side.h"
// WP-238 FR1 variant: dependent Function friend in global ns, `::h(T)` vs `h(T)`.
// clang++-19: `::h(T)` requires prior decl in `::` (error on `S<long>`), while
// unqualified `h(T)` declares a new `::h(long)` -> must differ.
int h(double);
template <class T> struct S {
#ifdef B
  friend int ::h(T);
#else
  friend int h(T);
#endif
private:
  static const int p = 1;
};
