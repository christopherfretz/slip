#include "side.h"
// WP-207 (N2 / K8): implicit virtual copy-assignment operator in a derived
// class whose bases keep `D`'s `DefinitionBits` (`POLYMORPHIC`, non-trivial
// copy assignment) identical on both sides. On side A `D`'s implicit
// `operator=(const D &)` overrides `[V::operator=(const D &), Mid::operator=(const D &)]`;
// on side B it overrides `[V::operator=(const D &)]`. Leaving out implicit
// virtual `operator=` would leave `D` unchanged.
struct D;
struct V {
  virtual V &operator=(const D &) { return *this; }
};
struct Mid {
#ifndef B
  virtual Mid &operator=(const D &) { return *this; }
#else
  Mid &operator=(const D &) { return *this; }
#endif
};
struct D : V, Mid {};
