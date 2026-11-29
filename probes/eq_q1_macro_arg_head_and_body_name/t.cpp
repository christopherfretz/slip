// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;

#define FRK(h, n, e) h friend class n; static constexpr int k = e;
namespace N {
constexpr int K = 3;
template<class U> requires C<U> class X;
struct S {
#ifdef B
  FRK(template<class U> requires C<U>, N::X, K)
#else
  FRK(template<class U> requires C<U>, X, K)
#endif
};
}
