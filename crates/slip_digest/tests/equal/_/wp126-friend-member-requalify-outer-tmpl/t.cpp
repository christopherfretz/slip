// std: c++20
#include "side.h"
// WP-126 FR2 (MF, probe o3): requalifying a friend member class template
// inside a nested class template of an outer class template must stay equal
// (relative depth in `write_friend_heads_key`).
template<class T> struct O {
  template<class U> struct In;
  template<class V> struct S {
#ifdef B
    template<class U> friend struct O::In;
#else
    template<class U> friend struct In;
#endif
  };
};
O<int>::S<int> s;
