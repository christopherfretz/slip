#include "side.h"
// WP-207: `final` override in an instantiated class template under a valid
// rename of the parameter type (`Arg` -> `Arg2`): equal.
#ifndef B
struct Arg { int m; };
struct I { virtual int f(Arg *) const { return 1; } };
#else
struct Arg2 { int m; };
struct I { virtual int f(Arg2 *) const { return 1; } };
#endif
template <class T> struct D : I {
  int f(T *) const final { return 2; }
};
#ifndef B
D<Arg> d{};
#else
D<Arg2> d{};
#endif
