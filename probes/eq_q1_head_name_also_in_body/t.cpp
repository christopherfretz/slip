// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;

namespace N {
constexpr int K = 3;
template<class U> requires C<U> class X;
template<int v> requires (v > K) struct Y;
struct S {
  static_assert(C<int>);
  static constexpr int k = K;
#ifdef B
  template<class U> requires C<U> friend class N::X;
  template<int v> requires (v > K) friend struct N::Y;
#else
  template<class U> requires C<U> friend class X;
  template<int v> requires (v > K) friend struct Y;
#endif
  int m[K];
};
}
