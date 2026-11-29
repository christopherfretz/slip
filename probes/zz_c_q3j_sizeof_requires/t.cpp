// std: c++20
#include "side.h"
namespace N {
template<class U> requires (sizeof(U) > 0) class X;
struct S {
#ifdef B
  template<class U> requires (sizeof(U) > 0) friend class N::X;
#else
  template<class U> requires (sizeof(U) > 0) friend class X;
#endif
};
}
