// std: c++20
#include "side.h"

namespace N {
constexpr int K = 2;
constexpr long L = 2;
struct S {
#ifdef B
  template<decltype(L+0) p> friend struct X;
#else
  template<decltype(K+0) p> friend struct X;
#endif
};
}
