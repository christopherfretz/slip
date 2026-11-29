// std: c++20
#include "side.h"

namespace N {
template<class U, unsigned long p> struct X;
template<class V> struct S {
#ifdef B
  template<class U, decltype(sizeof(sizeof(V))) p> friend struct N::X;
#else
  template<class U, decltype(sizeof(sizeof(U))) p> friend struct N::X;
#endif
};
}
