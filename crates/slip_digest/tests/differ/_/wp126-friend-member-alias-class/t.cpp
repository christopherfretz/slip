// std: c++20
#include "side.h"
// WP-126 item 1: friend class named through a member alias of the enclosing class holding an own spelling vs one that does not.
int f(int);
template<int N> struct Bq { struct Y {}; };
template<class T> struct Outer {
  using Alias1 = Bq<sizeof(sizeof(f(T())))>;
  using Alias2 = Bq<8>;
  struct Inner {
#ifdef B
    friend struct Alias2::Y;
#else
    friend struct Alias1::Y;
#endif
  };
};
