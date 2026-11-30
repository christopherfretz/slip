// std: c++20
#include "side.h"
// WP-211 (MF-B variant): member form with outer-param NTTP type, instantiated.
template<class T> struct O {
  template<T v> struct In;
  template<class V> struct S {
#ifdef B
    template<T v> friend struct O::In;
#else
    template<T v> friend struct In;
#endif
  };
};
O<int>::S<int> s;
