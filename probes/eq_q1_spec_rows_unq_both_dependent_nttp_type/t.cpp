// std: c++20
#include "side.h"
struct A { using type = int; };
struct A2 { using type = int; };
namespace N {
template<int v> struct Y;
template<class V> struct S {
  template<typename V::type v> friend struct Y;
};
#ifdef B
S<A> s;
#else
S<A> s;
#endif
}
