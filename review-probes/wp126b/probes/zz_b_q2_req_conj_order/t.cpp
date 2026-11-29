// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) == 4;
template<class T> concept D = alignof(T) == 4;
namespace N { template<class U> requires C<U> && D<U> class X; }
struct S {
#ifdef B
  template<class U> requires D<U> && C<U> friend class N::X;
#else
  template<class U> requires C<U> && D<U> friend class N::X;
#endif
};
