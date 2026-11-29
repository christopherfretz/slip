// std: c++20
#include "side.h"
namespace N { template<int> class X; }
struct S {
#ifdef B
  template<long V> friend class N::X;
#else
  template<int V> friend class N::X;
#endif
};
