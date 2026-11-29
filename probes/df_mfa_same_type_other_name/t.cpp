// std: c++20
#include "side.h"

namespace N {
constexpr int K = 2;
constexpr int L = 2;
template<int p> struct X;
template<class V> struct S {
#ifdef B
  template<decltype(L+0) p> friend struct N::X;
#else
  template<decltype(K+0) p> friend struct X;
#endif
};
S<int> s;
}
