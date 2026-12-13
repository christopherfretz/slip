// std: c++20
#include "side.h"
// WP-433 review probe: as p1, instantiated.
namespace N {
template<class U> class X;
template<class T> struct O {
  template<class U> struct X;
  template<class V> struct S {
#ifdef B
    template<class U> friend class N::X;
#else
    template<class U> friend class X;
#endif
  };
};
O<int>::S<int> s;
}
