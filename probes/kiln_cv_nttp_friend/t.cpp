// std: c++20
#include "side.h"

namespace N {
constexpr int K = 2;
template<int> struct X;
struct S {
#ifdef B
  template<decltype(K) k> friend struct N::X;
#else
  template<decltype(K) k> friend struct X;
#endif
};
}
