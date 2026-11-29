// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) == 4;
namespace N { template<class U> class X; }
template<class T> struct S {
#ifdef B
  template<class U> requires C<U> friend class N::X;
#else
  template<class U> friend class N::X;
#endif
};
S<int> s;
