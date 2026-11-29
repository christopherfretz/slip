// std: c++20
#include "side.h"
namespace N { template<class U> requires (sizeof(U) == 4) class X; }
struct S {
#ifdef B
  template<class U> requires (sizeof(U) == 2 + 2) friend class N::X;
#else
  template<class U> requires (sizeof(U) == 4) friend class N::X;
#endif
};
