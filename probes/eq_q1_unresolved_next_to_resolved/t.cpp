// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;

template<class T> struct O { template<class U> requires C<U> struct In; };
namespace N {
template<class U> requires C<U> class X;
template<class V> struct S {
  template<class U> requires C<U> friend struct O<V>::In;
#ifdef B
  template<class U> requires C<U> friend class N::X;
#else
  template<class U> requires C<U> friend class X;
#endif
};
}
