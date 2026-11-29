// std: c++20
#include "side.h"
template<class T> struct O {
  template<class P, template<class Q, P> class TT> struct In;
  template<class V> struct S {
#ifdef B
    template<class P, template<class Q, T> class TT> friend struct O::In;
#else
    template<class P, template<class Q, P> class TT> friend struct O::In;
#endif
  };
};
O<int>::S<long> s;
