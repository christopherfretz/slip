// std: c++20
#include "side.h"

#define FR1(c, n) template<decltype(c+0) k> friend struct n;
namespace N {
constexpr int K = 2;
constexpr int L = 2;
template<int> struct X;
template<int> struct Y;
struct S {
#ifdef B
  FR1(K, N::X) FR1(L, N::Y)
#else
  FR1(K, X) FR1(K, Y)
#endif
};
}
