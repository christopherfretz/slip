// std: c++20
#include "side.h"
template<class A> struct O1 { template<class B2> struct O2 {
  template<class U, template<class> class TT> struct In;
  template<class V> struct S {
#ifdef B
    template<class U, template<class> class TT> friend struct O2::In;
#else
    template<class U, template<class> class TT> friend struct In;
#endif
  };
}; };
O1<int>::O2<long>::S<char> s;
