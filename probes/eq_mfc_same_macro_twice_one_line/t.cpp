// std: c++20
#include "side.h"

#define FR1(n) template<decltype(K+0) k> friend struct n;
namespace N {
constexpr int K = 2;
template<int> struct X;
template<int> struct Y;
struct S {
#ifdef B
  FR1(N::X) FR1(N::Y)
#else
  FR1(X) FR1(Y)
#endif
};
}
