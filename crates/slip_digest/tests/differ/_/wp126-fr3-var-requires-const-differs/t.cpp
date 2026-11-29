// std: c++20
#include "side.h"
// WP-126 FR3 variant negative: another constant of the same value in the requires-clause.
namespace N {
constexpr int K = 3;
constexpr int L = 3;
template<int n> requires (n > K) class X;
struct S {
#ifdef B
  template<int n> requires (n > L) friend class N::X;
#else
  template<int n> requires (n > K) friend class N::X;
#endif
};
}
