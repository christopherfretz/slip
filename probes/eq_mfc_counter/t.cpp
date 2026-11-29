// std: c++20
#include "side.h"

#define FRC(n) template<decltype(K + __COUNTER__) k> friend struct n;
namespace N {
constexpr int K = 2;
template<int> struct X;
template<int> struct Y;
struct S {
#ifdef B
  FRC(N::X) FRC(N::Y)
#else
  FRC(X) FRC(Y)
#endif
};
}
