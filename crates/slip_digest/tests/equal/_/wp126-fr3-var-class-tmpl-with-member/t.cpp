// std: c++20
#include "side.h"
// WP-126 FR3 variant: the friend in a class template that uses its own parameter elsewhere.
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class U> requires C<U> class X;
template<class V> struct S {
#ifdef B
  template<class U> requires C<U> friend class N::X;
#else
  template<class U> requires C<U> friend class X;
#endif
  V v;
};
S<int> s;
}
