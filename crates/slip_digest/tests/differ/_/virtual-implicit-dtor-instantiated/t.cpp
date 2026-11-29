#include "side.h"
// WP-207 (M4): instantiated class template with an implicit virtual destructor
// whose override list changes while `bases` and `DefinitionBits` stay identical.
struct V { virtual ~V() {} };
struct Mid {
#ifndef B
  virtual ~Mid() {}
#else
  ~Mid() {}
#endif
};
template <class T> struct D : V, T {};
D<Mid> d;
