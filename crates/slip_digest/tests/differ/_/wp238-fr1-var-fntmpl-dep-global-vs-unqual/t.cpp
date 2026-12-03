// std: c++20
#include "side.h"
// WP-238 FR1 variant: dependent FunctionTemplate friend in global ns with inline ns,
// `::h2(U, T)` vs `h2(U, T)`.
// clang++-19: `::h2` befriends `v1::h2(U, int)`, while unqualified `h2` declares `::h2` -> must differ.
inline namespace v1 { template <class U> int h2(U, int); }
template <class T> struct S {
#ifdef B
  template <class U> friend int ::h2(U, T);
#else
  template <class U> friend int h2(U, T);
#endif
};
