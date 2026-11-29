// std: c++20
#include "side.h"
// WP-126 FR3 variant: the target's head default argument names a namespace-scope constant.
namespace N {
constexpr int K = 3;
template<int n = K> class X;
struct S {
#ifdef B
  template<int n> friend class N::X;
#else
  template<int n> friend class X;
#endif
};
}
