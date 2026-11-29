// std: c++20
#include "side.h"
namespace N {
template<class U> class X;
template<class T> struct A { template<class W> struct S {
#ifdef B
  template<class U> friend class N::X;
#else
  template<class U> friend class X;
#endif
}; };
A<int>::S<int> s;
}
