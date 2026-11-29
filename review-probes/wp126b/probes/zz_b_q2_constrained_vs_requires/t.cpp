// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) == 4;
namespace N { template<C U> class X; }
struct S {
#ifdef B
  template<class U> requires C<U> friend class N::X;
#else
  template<C U> friend class N::X;
#endif
};
