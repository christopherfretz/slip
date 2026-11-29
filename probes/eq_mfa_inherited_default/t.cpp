// std: c++20
#include "side.h"

namespace N {
constexpr int K = 2;
template<class U = int, decltype(K+0) p = K> struct X;
struct S {
#ifdef B
  template<class U, decltype(K+0) p> friend struct N::X;
#else
  template<class U, decltype(K+0) p> friend struct X;
#endif
};
}
