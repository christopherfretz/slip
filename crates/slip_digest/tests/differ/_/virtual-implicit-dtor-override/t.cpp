#include "side.h"
// WP-207 (M4): implicit virtual destructor in a derived class whose bases
// keep `D`'s `DefinitionBits` (`POLYMORPHIC`, non-trivial dtor) identical on
// both sides. On side A `D`'s implicit `~D()` overrides `[V::~V(), Mid::~Mid()]`;
// on side B it overrides `[V::~V()]`. Leaving out implicit destructors would
// leave `D` unchanged.
struct V { virtual ~V() {} };
struct Mid {
#ifndef B
  virtual ~Mid() {}
#else
  ~Mid() {}
#endif
};
struct D : V, Mid {};
