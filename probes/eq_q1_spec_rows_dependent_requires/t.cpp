// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;

struct A { static constexpr int k = 1; };
namespace N {
template<class V> struct S {
  template<int v> requires (v > V::k) friend struct Z;
};
template<class U> requires C<U> class X;
template<class V> struct T {
#ifdef B
  template<class U> requires C<U> friend class N::X;
#else
  template<class U> requires C<U> friend class X;
#endif
  static constexpr int q = V::k;
};
T<A> t;
}
