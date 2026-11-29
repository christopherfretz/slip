// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;

namespace N {
template<class U> class X;
template<class V> struct S {
  static_assert(C<int>);
#ifdef B
  template<class U> requires D<V> friend class N::X;
#else
  template<class U> requires C<V> friend class N::X;
#endif
};
}
