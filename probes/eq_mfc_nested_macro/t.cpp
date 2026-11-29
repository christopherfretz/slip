// std: c++20
#include "side.h"

#define HD(e) template<decltype(e+0) k>
#define FR2(n, m) HD(K) friend struct n; HD(K) friend struct m;
namespace N {
constexpr int K = 2;
template<int> struct X;
template<int> struct Y;
struct S {
#ifdef B
  FR2(N::X, N::Y)
#else
  FR2(X, Y)
#endif
};
}
