// std: c++20
#include "side.h"
struct A { using type = int; };
namespace N {
template<int v> struct Y;
template<class V> struct S {
#ifdef B
  template<typename V::type v> friend struct ::N::Y;
#else
  template<typename V::type v> friend struct N::Y;
#endif
};
S<A> s;
}
