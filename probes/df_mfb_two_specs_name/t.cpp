// std: c++20
#include "side.h"

namespace N {
constexpr int K = 1;
constexpr int L = 1;
template<int> struct Y;
template<class V> struct S {
#ifdef B
  template<decltype(V{} + L) v> friend struct Y;
#else
  template<decltype(V{} + K) v> friend struct Y;
#endif
};
S<int> a;
S<short> b;
}
