// std: c++20
#include "side.h"
// WP-211 (MF-A, eq_ty7): decltype(K) in member friend class template head (uninstantiated).
constexpr int K = 2;
template<class T> struct O {
  template<class U, decltype(K) p> struct In;
  template<class V> struct S {
#ifdef B
    template<class U, decltype(K) p> friend struct O::In;
#else
    template<class U, decltype(K) p> friend struct In;
#endif
  };
};
