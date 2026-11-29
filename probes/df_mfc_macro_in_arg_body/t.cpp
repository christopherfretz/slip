// std: c++20
#include "side.h"

#define KK K
#define LL L
#define FR(e, f, n) template<decltype(e+0) k> friend struct n; static constexpr int z = f;
namespace N {
constexpr int K = 2;
constexpr int L = 2;
template<int> struct X;
struct S {
#ifdef B
  FR(KK, LL, N::X)
#else
  FR(KK, KK, X)
#endif
};
}
