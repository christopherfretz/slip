// std: c++20
#include "side.h"
namespace N { template<class... U> class X; }
struct S {
#ifdef B
  template<class U> friend class N::X;
#else
  template<class... U> friend class N::X;
#endif
};
