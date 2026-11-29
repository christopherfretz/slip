// std: c++20
#include "side.h"
// WP-126 FR3 (SF2, probe d14; kills M2): as `-outer-vs-own-param`, in a nested template
// template parameter of a member template's friend.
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
