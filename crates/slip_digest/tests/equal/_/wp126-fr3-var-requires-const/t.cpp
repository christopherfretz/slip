// std: c++20
#include "side.h"
// WP-126 FR3 variant: a requires-clause names a namespace-scope constant, requalified with it.
namespace N {
constexpr int K = 3;
template<int n> requires (n > K) class X;
struct S {
#ifdef B
  template<int n> requires (n > N::K) friend class N::X;
#else
  template<int n> requires (n > K) friend class X;
#endif
};
}
