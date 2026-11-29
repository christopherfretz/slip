#include "side.h"
// WP-207: a class template whose virtual member is never instantiated writes
// its declaration-level virtual overrides list only. Here `Uninst` is never
// instantiated; `Uninst::f()` overrides the non-dependent base `I::f()` on
// side A only, changing `Uninst` (and `Uninst::f()`).
struct I {
#ifndef B
  virtual int f() const { return 1; }
#else
  int f() const { return 1; }
#endif
};
template <class T> struct Uninst : I {
  virtual int f() const { return 2; }
  virtual int g(T) const { return 3; }
};
