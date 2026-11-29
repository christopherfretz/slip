// std: c++20
#include "side.h"

#define HD(e) template<decltype(e+0) k>
#define FR2(a, n, b, m) HD(a) friend struct n; HD(b) friend struct m;
namespace N {
constexpr int K = 2;
constexpr int L = 2;
template<int> struct X;
template<int> struct Y;
struct S {
#ifdef B
  FR2(K, N::X, L, N::Y)
#else
  FR2(K, X, K, Y)
#endif
};
}
