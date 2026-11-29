// std: c++20
#include "side.h"

namespace N {
constexpr int K = 2;
template<int> struct X;
#ifdef B
template<decltype(K) k> struct X;
#else
template<const int k> struct X;
#endif
}
