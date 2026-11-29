// std: c++20
#include "side.h"
// WP-126 FR3 variant: a friend class template in a member class template of a class template
// in a namespace.
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class U> requires C<U> class X;
template<class V> struct O {
  template<class W> struct S {
#ifdef B
    template<class U> requires C<U> friend class N::X;
#else
    template<class U> requires C<U> friend class X;
#endif
  };
};
O<int>::S<long> s;
}
