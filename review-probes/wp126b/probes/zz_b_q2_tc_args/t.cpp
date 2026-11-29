// std: c++20
#include "side.h"
template<class T, class V> concept C2 = sizeof(T) == sizeof(V);
namespace N { template<C2<int> U> class X; }
struct S {
#ifdef B
  template<C2<long> U> friend class N::X;
#else
  template<C2<int> U> friend class N::X;
#endif
};
