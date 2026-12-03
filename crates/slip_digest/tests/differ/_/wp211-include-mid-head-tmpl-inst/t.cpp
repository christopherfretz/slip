// std: c++20
#include "side.h"
// WP-211 (include-mid-head variant): instantiated class template.
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
namespace N {
template<class U> requires C<U> && D<U> class X;
template<class V> struct S {
#ifdef B
  template<class U> requires C<U>
#include "mid.h"
  friend class N::X;
#else
  template<class U> requires C<U>
#include "mid.h"
  friend class X;
#endif
};
S<int> s;
}
