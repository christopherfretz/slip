// std: c++20
#include "side.h"

namespace N {
constexpr int K = 2;
constexpr int L = 2;
struct O {
  template<int p> struct In;
  struct S {
#ifdef B
    template<decltype(L+0) p> friend struct In;
#else
    template<decltype(K+0) p> friend struct In;
#endif
  };
};
}
