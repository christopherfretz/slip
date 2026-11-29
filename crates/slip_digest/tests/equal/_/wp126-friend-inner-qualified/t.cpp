// std: c++20
#include "side.h"
// WP-126 item 1: friend class written with and without its enclosing qualifier is equal and determinate.
template<class T> struct Outer {
  struct Sibling {};
  struct Inner {
#ifdef B
    friend class Outer::Sibling;
#else
    friend struct Sibling;
#endif
  };
};
