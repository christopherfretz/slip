// std: c++20
#include "side.h"

#define KK K
#define FR(e, n) template<decltype(e+0) k> friend struct n; static constexpr int z = e;
namespace N {
constexpr int K = 2;
template<int> struct X;
struct S {
#ifdef B
  FR(KK, N::X)
#else
  FR(KK, X)
#endif
};
}
