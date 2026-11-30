// std: c++20
#include "side.h"
// WP-211 (MF-A variant): member friend class template with decltype(K) and target default, instantiated.
constexpr int K = 2;
template<class T> struct O {
  template<class U, decltype(K) p, class D = decltype(K)*> struct In;
  template<class V> struct S {
#ifdef B
    template<class U, decltype(K) p, class D> friend struct O::In;
#else
    template<class U, decltype(K) p, class D> friend struct In;
#endif
  };
};
O<int>::S<int> s;
