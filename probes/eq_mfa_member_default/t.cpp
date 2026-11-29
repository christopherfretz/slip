// std: c++20
#include "side.h"

namespace N {
constexpr int K = 2;
struct O {
  template<decltype(K+0) p = K> struct In;
  struct S {
#ifdef B
    template<decltype(K+0) p> friend struct O::In;
#else
    template<decltype(K+0) p> friend struct In;
#endif
  };
};
}
