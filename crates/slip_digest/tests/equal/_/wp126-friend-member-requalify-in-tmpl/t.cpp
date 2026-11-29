// std: c++20
#include "side.h"
// WP-126 FR2 (MF, probe o3c): requalifying a friend member class template
// inside a member class template `S<V>` (where the friend head is one level
// deeper than `O::In`'s head) must stay equal.
struct O {
  template<class U> struct In;
  template<class V> struct S {
#ifdef B
    template<class U> friend struct O::In;
#else
    template<class U> friend struct In;
#endif
  };
};
O::S<int> s;
