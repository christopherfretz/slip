// std: c++20
#include "side.h"
// WP-211 (MF-A member meaning change): decltype(K) vs decltype(L) in member friend head.
constexpr int K = 2;
constexpr int L = 2;
template<class T> struct O {
  template<class U, decltype(K) p> struct In;
  template<class V> struct S {
#ifdef B
    template<class U, decltype(L) p> friend struct O::In;
#else
    template<class U, decltype(K) p> friend struct In;
#endif
  };
};
