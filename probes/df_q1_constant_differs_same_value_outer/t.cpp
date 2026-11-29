// std: c++20
#include "side.h"

namespace N {
constexpr int K = 1; constexpr int L = 1;
template<int v> struct Y;
template<class V> struct S {
#ifdef B
  template<int v> requires (v > L + sizeof(V)) friend struct N::Y;
#else
  template<int v> requires (v > K + sizeof(V)) friend struct N::Y;
#endif
};
}
