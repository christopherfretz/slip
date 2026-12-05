#include "side.h"
// §5.5 RecordData `members-virtual-overrides` (WP-207, N4 & SF3 / K4): `C::f()`
// is virtual with identical key, bases (`Mid`), and `DefinitionBits` on both
// sides, overriding indirect base `Root::f()` (not overridden by `Mid`) on
// side A and nothing on side B.
struct Root {
#ifndef B
  virtual int f() const { return 1; }
#else
  int f() const { return 1; }
#endif
};
struct Mid : Root {};
struct C : Mid {
  virtual int f() const { return 2; }
};
